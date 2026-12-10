//! Receipt input is untrusted data. Preview is read-only; application never cleans files.
use crate::{Error, Result, Store, batches::BatchDetail};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
};

const LIMIT: usize = 2 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReceiptItem {
    #[serde(rename = "ref")]
    pub reference: String,
    pub status: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub outputs: Vec<String>,
}
impl ReceiptItem {
    fn note(&self) -> &str {
        match self.status.as_str() {
            "failed" if !self.reason.is_empty() => &self.reason,
            "needs_user" if !self.question.is_empty() => &self.question,
            _ => &self.summary,
        }
    }
}
#[derive(Debug, Deserialize)]
struct JsonReceipt {
    format: String,
    version: String,
    batch_id: String,
    items: Vec<ReceiptItem>,
}
#[derive(Debug, PartialEq)]
pub struct ParsedReceipt {
    pub batch: Option<String>,
    pub items: Vec<ReceiptItem>,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    #[serde(rename = "ref")]
    pub reference: String,
    pub previous: String,
    pub status: String,
    pub note: String,
    pub outputs: Vec<String>,
    pub included: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptPreview {
    pub batch_id: String,
    pub requires_batch_confirmation: bool,
    pub unknown_refs: Vec<String>,
    pub rows: Vec<PreviewRow>,
    pub token: String,
}
fn invalid<T>() -> Result<T> {
    Err(Error::InvalidReceipt)
}
fn clean_key(line: &str) -> &str {
    line.trim()
        .trim_start_matches(['-', '*'])
        .trim()
        .trim_matches('*')
        .trim()
}
fn split_field(line: &str) -> Option<(&str, &str)> {
    let line = clean_key(line);
    let pos = line.find([':', '：'])?;
    Some((
        line[..pos].trim().trim_matches('*').trim(),
        line[pos..]
            .chars()
            .next()
            .map(|c| &line[pos + c.len_utf8()..])?
            .trim(),
    ))
}
fn ref_valid(value: &str) -> bool {
    let b = value.as_bytes();
    (3..=6).contains(&b.len()) && b[0] == b'I' && b[1..].iter().all(u8::is_ascii_digit)
}
// Extract destinations as claims only. Never fetch URLs or access returned file paths here.
fn output_claims(note: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = note.char_indices().collect();
    let mut out = Vec::new();
    let mut n = 0;
    while n < chars.len() {
        let (i, c) = chars[n];
        let rest = &note[i..];
        let drive = c.is_ascii_alphabetic()
            && rest.as_bytes().get(1) == Some(&b':')
            && matches!(rest.as_bytes().get(2), Some(b'/') | Some(b'\\'));
        let url = ["https://", "http://", "file://", "sandbox:/"]
            .iter()
            .any(|prefix| rest.starts_with(prefix));
        if !drive && !url {
            n += 1;
            continue;
        }
        let quote = if n > 0 && matches!(chars[n - 1].1, '`' | '"' | '\'') {
            Some(chars[n - 1].1)
        } else {
            None
        };
        let len = rest
            .char_indices()
            .find(|(_, v)| {
                if let Some(q) = quote {
                    *v == q || *v == '\n'
                } else {
                    matches!(
                        *v,
                        '\n' | '\r' | '`' | '"' | '\'' | '<' | '>' | '|' | '｜' | ')' | ']'
                    ) || (url && v.is_whitespace())
                }
            })
            .map(|(j, _)| j)
            .unwrap_or(rest.len());
        let value = rest[..len]
            .trim()
            .trim_end_matches(['.', ',', '。', '，', ';', '；']);
        if !value.is_empty() && !out.iter().any(|x| x == value) {
            out.push(value.to_string());
        }
        n += 1;
        while n < chars.len() && chars[n].0 < i + len {
            n += 1;
        }
    }
    out
}
pub fn parse(input: &str) -> Result<ParsedReceipt> {
    if input.len() > LIMIT || input.contains('\0') {
        return invalid();
    }
    let input = input.trim().trim_start_matches('\u{feff}').trim();
    if input.starts_with('{') {
        let json: JsonReceipt = serde_json::from_str(input).map_err(|_| Error::InvalidReceipt)?;
        if json.format != "context-receipt"
            || json.version != "0.1"
            || json.batch_id.trim().is_empty()
        {
            return invalid();
        }
        return validate(ParsedReceipt {
            batch: Some(json.batch_id),
            items: json.items,
        });
    }
    // A dedicated fence has priority, including the last one when AI revises its answer.
    let mut blocks = Vec::new();
    let mut active: Option<(char, usize, String)> = None;
    for line in input.lines() {
        let t = line.trim();
        if let Some((marker, width, body)) = &mut active {
            if t.chars().all(|c| c == *marker) && t.len() >= *width {
                blocks.push(std::mem::take(body));
                active = None;
            } else {
                body.push_str(line);
                body.push('\n');
            }
        } else if t.starts_with("```context-receipt") || t.starts_with("~~~context-receipt") {
            let marker = t.chars().next().unwrap();
            let width = t.chars().take_while(|c| *c == marker).count();
            if t[width..].trim() == "context-receipt" {
                active = Some((marker, width, String::new()));
            }
        }
    }
    if active.is_some() {
        return invalid();
    }
    let strict = !blocks.is_empty();
    let body = blocks.last().map(String::as_str).unwrap_or(input);
    let mut batch: Option<String> = None;
    let mut items = Vec::new();
    for line in body.lines() {
        let Some((key, value)) = split_field(line) else {
            continue;
        };
        if key.eq_ignore_ascii_case("batch") {
            let value = value.trim_matches(['`', '*', '"', '\'']).trim();
            if value.is_empty() || batch.as_ref().is_some_and(|b| b != value) {
                return invalid();
            }
            batch = Some(value.into());
            continue;
        }
        let reference = key.to_ascii_uppercase();
        if !ref_valid(&reference) {
            continue;
        }
        let (status, note) = value
            .split_once(['|', '｜'])
            .map(|(s, n)| (s.trim(), n.trim()))
            .unwrap_or((value.trim(), ""));
        let status = status
            .trim_matches('*')
            .to_ascii_lowercase()
            .replace(' ', "_");
        if !["done", "failed", "needs_user"].contains(&status.as_str()) {
            return invalid();
        }
        let outputs = if status == "done" {
            output_claims(note)
        } else {
            vec![]
        };
        items.push(ReceiptItem {
            reference,
            status,
            summary: note.into(),
            question: String::new(),
            reason: String::new(),
            outputs,
        });
    }
    if strict && batch.is_none() {
        return invalid();
    }
    validate(ParsedReceipt { batch, items })
}
fn validate(mut parsed: ParsedReceipt) -> Result<ParsedReceipt> {
    if parsed.items.is_empty() || parsed.items.len() > 10000 {
        return invalid();
    }
    let mut seen = HashSet::new();
    for item in &mut parsed.items {
        item.reference = item.reference.to_ascii_uppercase();
        item.status = item.status.to_ascii_lowercase();
        if !ref_valid(&item.reference)
            || !seen.insert(item.reference.clone())
            || !["done", "failed", "needs_user"].contains(&item.status.as_str())
            || item.outputs.len() > 100
            || item
                .outputs
                .iter()
                .any(|v| v.len() > 32768 || v.chars().any(char::is_control))
        {
            return invalid();
        }
    }
    Ok(parsed)
}
impl Store {
    pub fn preview_receipt(&self, id: &str, input: &str) -> Result<ReceiptPreview> {
        let parsed = parse(input)?;
        if self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM cleanup_jobs WHERE batch_id=?1 AND state='pending')",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Error::InvalidBatch);
        }
        let detail = self.batch_detail(id)?;
        if !["copied", "handed_off", "receipt_applied"].contains(&detail.batch.state.as_str())
            || self.request_needs_resend(id)?
        {
            return Err(Error::InvalidBatch);
        }
        if parsed.batch.as_ref().is_some_and(|v| v != id) {
            return Err(Error::ReceiptBatchMismatch);
        }
        let mut unknown_refs = Vec::new();
        for p in &parsed.items {
            if !detail
                .items
                .iter()
                .any(|e| e.reference == p.reference && e.disposition.is_none())
            {
                unknown_refs.push(p.reference.clone());
            }
        }
        let rows: Vec<PreviewRow> = detail
            .items
            .iter()
            .map(|e| {
                let p = parsed
                    .items
                    .iter()
                    .find(|p| p.reference == e.reference && e.disposition.is_none());
                PreviewRow {
                    reference: e.reference.clone(),
                    previous: e.result.clone(),
                    status: p.map(|p| p.status.clone()).unwrap_or(e.result.clone()),
                    note: p
                        .map(|p| p.note().to_string())
                        .unwrap_or(e.result_note.clone().unwrap_or_default()),
                    outputs: p.map(|p| p.outputs.clone()).unwrap_or(e.outputs.clone()),
                    included: p.is_some(),
                }
            })
            .collect();
        if !rows.iter().any(|r| r.included) {
            return invalid();
        }
        // Optimistic concurrency: any intervening receipt, handoff or request event invalidates preview.
        let event: i64 =
            self.connection
                .query_row("SELECT COALESCE(MAX(id),0) FROM events", [], |r| r.get(0))?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&detail)?.hash(&mut h);
        input.hash(&mut h);
        event.hash(&mut h);
        Ok(ReceiptPreview {
            batch_id: id.into(),
            requires_batch_confirmation: parsed.batch.is_none(),
            unknown_refs,
            rows,
            token: format!("{:016x}", h.finish()),
        })
    }
    pub fn apply_receipt(
        &mut self,
        id: &str,
        input: &str,
        token: &str,
        confirm_batch: bool,
    ) -> Result<BatchDetail> {
        self.apply_result_input(id, input, token, confirm_batch, "receipt_applied")
    }
    pub fn apply_manual_result(
        &mut self,
        id: &str,
        input: &str,
        token: &str,
    ) -> Result<BatchDetail> {
        let parsed = parse(input)?;
        if parsed.batch.as_deref() != Some(id)
            || parsed.items.len() != 1
            || !self
                .batch_detail(id)?
                .items
                .iter()
                .any(|e| e.reference == parsed.items[0].reference && e.disposition.is_none())
        {
            return Err(Error::InvalidReceipt);
        }
        self.apply_result_input(id, input, token, false, "manual_result_applied")
    }
    fn apply_result_input(
        &mut self,
        id: &str,
        input: &str,
        token: &str,
        confirm_batch: bool,
        event_type: &str,
    ) -> Result<BatchDetail> {
        // Lock before recomputing the preview, including against another connection.
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| {
            let preview = self.preview_receipt(id, input)?;
            if preview.token != token || (preview.requires_batch_confirmation && !confirm_batch) {
                return Err(Error::StaleReceipt);
            }
            let now = chrono::Local::now().to_rfc3339();
            for row in preview.rows.iter().filter(|r| r.included) {
                let changed=self.connection.execute("UPDATE batch_items SET result=?3,result_note=?4,outputs=?5,verify='unverified' WHERE batch_id=?1 AND ref=?2 AND disposition IS NULL AND item_id IS NOT NULL",params![id,row.reference,row.status,row.note,serde_json::to_string(&row.outputs)?])?;
                if changed != 1 {
                    return Err(Error::StaleReceipt);
                }
            }
            self.connection.execute(
                "UPDATE batches SET state='receipt_applied' WHERE id=?1",
                [id],
            )?;
            self.connection.execute("INSERT INTO events(ts,type,payload) VALUES(?1,?2,?3)",params![now,event_type,serde_json::json!({"batch":id,"items":preview.rows.iter().filter(|r|r.included).count(),"unknown":preview.unknown_refs.len()}).to_string()])?;
            self.batch_detail(id)
        })();
        match result {
            Ok(detail) => {
                if let Err(e) = self.connection.execute_batch("COMMIT") {
                    let _ = self.connection.execute_batch("ROLLBACK");
                    return Err(e.into());
                }
                Ok(detail)
            }
            Err(e) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        batches::{SealRequest, SelectedItem},
        capture::Kind,
        items::{Capture, Source},
    };
    fn setup() -> (tempfile::TempDir, Store, String) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let mut store = Store::open(&root.join("fixture.db")).unwrap();
        let mut selected = Vec::new();
        for n in 1..=3 {
            let item = store
                .add_capture(
                    root,
                    Capture {
                        kind: Kind::Text,
                        text: format!("Original {n}"),
                        html: None,
                        png: None,
                        file: None,
                        note: "User note".into(),
                        topic: String::new(),
                        source: Source::default(),
                        related_item_id: None,
                    },
                )
                .unwrap();
            selected.push(SelectedItem {
                id: item.id,
                expected_updated_at: item.updated_at,
            });
        }
        let d = store
            .seal_batch(
                root,
                &SealRequest {
                    items: selected,
                    title: "Synthetic receipt trial".into(),
                    instruction: "Compare".into(),
                    template_id: None,
                    language: "en".into(),
                    purpose: String::new(),
                },
            )
            .unwrap();
        store.mark_handed_off(&d.batch.id, "manual").unwrap();
        (folder, store, d.batch.id)
    }
    #[test]
    fn real_world_text_variants_and_nine_synthetic_client_samples() {
        for sample in include_str!("../tests/fixtures/receipts/text-samples.json")
            .parse::<serde_json::Value>()
            .unwrap()
            .as_array()
            .unwrap()
        {
            let p = parse(sample["text"].as_str().unwrap()).unwrap();
            assert_eq!(p.items.len(), 1, "{}", sample["name"]);
            assert_eq!(p.items[0].reference, "I01");
            assert_eq!(p.items[0].status, "done");
        }
        let p=parse("```context-receipt\nbatch: old\nI01: failed\n```\nCorrection:\n```context-receipt\nbatch: new\nI01: done | Saved `D:/My Notes/结果.md` and https://example.test/result\n``` ").unwrap();
        assert_eq!(p.batch.as_deref(), Some("new"));
        assert_eq!(
            p.items[0].outputs,
            vec!["D:/My Notes/结果.md", "https://example.test/result"]
        );
        assert_eq!(
            parse("- **I01**： NEEDS USER ｜ Please confirm")
                .unwrap()
                .items[0]
                .status,
            "needs_user"
        );
        assert!(parse("```context-receipt\nI01: done\n```").is_err());
        assert!(parse("```context-receipt\nbatch: x\nI01: done").is_err());
        assert!(parse("batch: x\nbatch: y\nI01: done").is_err());
        assert!(parse("I01: done\ni01: failed").is_err());
        assert!(parse("I01: completed").is_err());
        assert!(parse("No work completed yet.").is_err());
        assert!(parse(&"x".repeat(LIMIT + 1)).is_err());
    }
    #[test]
    fn json_contract_and_claims_remain_unverified() {
        let p=parse(r#"{"format":"context-receipt","version":"0.1","batch_id":"x","items":[{"ref":"I01","status":"done","summary":"Saved","outputs":["sandbox:/mnt/data/result.md"]},{"ref":"I02","status":"failed","reason":"Cannot read image"}]}"#).unwrap();
        assert_eq!(p.items[1].note(), "Cannot read image");
        assert_eq!(p.items[0].outputs[0], "sandbox:/mnt/data/result.md");
        for text in [
            r#"{"format":"wrong","version":"0.1","batch_id":"x","items":[]}"#,
            r#"{"format":"context-receipt","version":"99","batch_id":"x","items":[]}"#,
            r#"{"format":"context-receipt","version":"0.1","batch_id":"x","items":[{"ref":"I01","status":"pending"}]}"#,
            r#"{"items":[]}"#,
        ] {
            assert!(parse(text).is_err());
        }
    }
    #[test]
    fn preview_is_readonly_partial_apply_persists_without_changing_materials_or_packs() {
        let (folder, mut s, id) = setup();
        let pack = s.batch_pack_directory(folder.path(), &id).unwrap();
        let original = std::fs::read(pack.join("context.md")).unwrap();
        let before = serde_json::to_value(s.batch_detail(&id).unwrap()).unwrap();
        let input = format!(
            "```yaml\nbatch: {id}\nI01: done | Saved `sandbox:/mnt/data/result.md`\nI02: failed | Could not read\nI99: done | Unknown item\n```"
        );
        let p = s.preview_receipt(&id, &input).unwrap();
        assert_eq!(p.unknown_refs, vec!["I99"]);
        assert_eq!(p.rows[2].status, "pending");
        assert!(!p.rows[2].included);
        assert!(!p.requires_batch_confirmation);
        assert_eq!(
            serde_json::to_value(s.batch_detail(&id).unwrap()).unwrap(),
            before
        );
        let d = s.apply_receipt(&id, &input, &p.token, false).unwrap();
        assert_eq!(d.batch.state, "receipt_applied");
        assert_eq!(d.items[0].result, "done");
        assert_eq!(d.items[1].result_note.as_deref(), Some("Could not read"));
        assert_eq!(d.items[2].result, "pending");
        assert_eq!(std::fs::read(pack.join("context.md")).unwrap(), original);
        assert_eq!(s.counts().unwrap().recycle, 0);
        assert_eq!(d.items[0].item.content_text, "Original 1");
        let verified: String = s
            .connection
            .query_row(
                "SELECT verify FROM batch_items WHERE batch_id=?1 AND ref='I01'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(verified, "unverified");
        assert!(s.apply_receipt(&id, &input, &p.token, false).is_err());
        drop(s);
        let s = Store::open(&folder.path().join("fixture.db")).unwrap();
        assert_eq!(s.batch_detail(&id).unwrap().items[0].result, "done");
    }
    #[test]
    fn batch_guard_manual_confirmation_staleness_and_atomic_rollback() {
        let (_folder, mut s, id) = setup();
        assert!(matches!(
            s.preview_receipt(&id, "batch: another\nI01: done"),
            Err(Error::ReceiptBatchMismatch)
        ));
        let input = "I01: done | Analysis completed";
        let p = s.preview_receipt(&id, input).unwrap();
        assert!(p.requires_batch_confirmation);
        assert!(s.apply_receipt(&id, input, &p.token, false).is_err());
        assert_eq!(s.batch_detail(&id).unwrap().items[0].result, "pending");
        s.mark_handed_off(&id, "folder").unwrap();
        assert!(s.apply_receipt(&id, input, &p.token, true).is_err());
        let p = s.preview_receipt(&id, input).unwrap();
        assert!(s.apply_receipt(&id, "I01: failed", &p.token, true).is_err());
        s.connection.execute_batch("CREATE TRIGGER receipt_fixture_failure BEFORE INSERT ON events WHEN NEW.type='receipt_applied' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(s.apply_receipt(&id, input, &p.token, true).is_err());
        assert_eq!(s.batch_detail(&id).unwrap().items[0].result, "pending");
        assert_eq!(s.batch(&id).unwrap().state, "handed_off");
        s.connection
            .execute_batch("DROP TRIGGER receipt_fixture_failure")
            .unwrap();
        s.apply_receipt(&id, input, &p.token, true).unwrap();
        let p = s
            .preview_receipt(&id, "I02: needs_user | Which version?")
            .unwrap();
        s.apply_receipt(&id, "I02: needs_user | Which version?", &p.token, true)
            .unwrap();
        assert_eq!(s.batch_detail(&id).unwrap().items[0].result, "done");
    }
    #[test]
    fn manual_result_is_single_row_guarded_atomic_and_audited() {
        let (_folder, mut s, id) = setup();
        let input=serde_json::json!({"format":"context-receipt","version":"0.1","batch_id":id,"items":[{"ref":"I01","status":"failed","reason":"Manual explanation","outputs":[]}]}).to_string();
        let p = s.preview_receipt(&id, &input).unwrap();
        s.connection.execute_batch("CREATE TEMP TRIGGER manual_failure BEFORE INSERT ON events WHEN NEW.type='manual_result_applied' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(s.apply_manual_result(&id, &input, &p.token).is_err());
        assert_eq!(s.batch_detail(&id).unwrap().items[0].result, "pending");
        s.connection
            .execute_batch("DROP TRIGGER manual_failure")
            .unwrap();
        let d = s.apply_manual_result(&id, &input, &p.token).unwrap();
        assert_eq!(d.items[0].result, "failed");
        assert_eq!(
            d.items[0].result_note.as_deref(),
            Some("Manual explanation")
        );
        assert_eq!(d.items[1].result, "pending");
        assert!(s.apply_manual_result(&id, &input, &p.token).is_err());
        let event: String = s
            .connection
            .query_row(
                "SELECT type FROM events ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(event, "manual_result_applied");
        assert!(s.apply_manual_result(&id, "I01: done", "invalid").is_err());
        assert!(
            s.apply_manual_result(&id, &input.replace("I01", "I99"), "invalid")
                .is_err()
        );
        assert_eq!(s.counts().unwrap().recycle, 0);
    }
}
