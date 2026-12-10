//! Local output checks. Destinations are untrusted claims; never fetch remote URLs.
use crate::{Error, Result, Store, pack};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};
const TEXT_LIMIT: u64 = 5 * 1024 * 1024;
const BATCH_BUDGET: u64 = 32 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputCheck {
    pub location: String,
    pub state: String,
    pub reason: String,
    pub fingerprint: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RowCheck {
    #[serde(rename = "ref")]
    pub reference: String,
    pub state: String,
    pub reason: String,
    pub outputs: Vec<OutputCheck>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub batch_id: String,
    pub rows: Vec<RowCheck>,
    pub token: String,
}
fn hash(value: &impl Hash) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn normalize(value: &str) -> String {
    let value = value
        .strip_prefix("\\\\?\\")
        .unwrap_or(value)
        .replace('\\', "/")
        .to_lowercase();
    let mut out = String::new();
    for c in value.chars() {
        if c != '/' || !out.ends_with('/') {
            out.push(c)
        }
    }
    out.trim_end_matches('/').to_string()
}
fn inside(path: &Path, root: &Path) -> bool {
    let p = normalize(&path.to_string_lossy());
    let r = normalize(&root.to_string_lossy());
    p == r || p.starts_with(&(r + "/"))
}
fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
            && path.is_absolute()
    }
    #[cfg(not(windows))]
    {
        path.is_absolute() && !path.to_string_lossy().starts_with("//")
    }
}
fn decode_text(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if bytes.len() % 2 != 0 {
            return None;
        }
        let little = bytes[0] == 0xff;
        let units = bytes[2..]
            .chunks_exact(2)
            .map(|b| {
                if little {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&units).ok()
    } else {
        String::from_utf8(bytes.to_vec()).ok()
    }
}
// Decode common URL, HTML and JSON path representations conservatively.
fn decode(value: &str) -> String {
    let mut value = value.to_string();
    for _ in 0..3 {
        let b = value.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() && b[i + 1..i + 3].iter().all(u8::is_ascii_hexdigit)
            {
                if let Ok(v) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            if b[i] == b'\\'
                && b.get(i + 1) == Some(&b'u')
                && i + 5 < b.len()
                && b[i + 2..i + 6].iter().all(u8::is_ascii_hexdigit)
            {
                if let Ok(v) = u32::from_str_radix(&value[i + 2..i + 6], 16) {
                    if let Some(c) = char::from_u32(v) {
                        let mut buf = [0; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        i += 6;
                        continue;
                    }
                }
            }
            if b[i] == b'&' {
                if let Some(end) = b[i..].iter().take(14).position(|c| *c == b';') {
                    let entity = &value[i + 1..i + end];
                    let c = match entity {
                        "sol" => Some('/'),
                        "bsol" => Some('\\'),
                        "colon" => Some(':'),
                        "amp" => Some('&'),
                        "quot" => Some('"'),
                        _ => entity
                            .strip_prefix("#x")
                            .or_else(|| entity.strip_prefix("#X"))
                            .and_then(|n| u32::from_str_radix(n, 16).ok())
                            .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                            .and_then(char::from_u32),
                    };
                    if let Some(c) = c {
                        let mut buf = [0; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        i += end + 1;
                        continue;
                    }
                }
            }
            out.push(b[i]);
            i += 1;
        }
        let next = String::from_utf8_lossy(&out).into_owned();
        if next == value {
            break;
        }
        value = next;
    }
    value.replace('\\', "/").replace("//", "/")
}
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            p => out.push(p.as_os_str()),
        }
    }
    out
}
fn temporary_reference(text: &str, parent: &Path, roots: &[PathBuf], assets: &[String]) -> bool {
    let text = decode(text);
    let folded = normalize(&text);
    if roots
        .iter()
        .any(|r| folded.contains(&(normalize(&r.to_string_lossy()) + "/")))
    {
        return true;
    }
    for token in text.split(|c: char| c.is_whitespace() || "\"'`<>()[]{}=,;".contains(c)) {
        let token = token
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        let lower = token.to_lowercase();
        if lower.starts_with("http:/") || lower.starts_with("https:/") || lower.starts_with("data:")
        {
            continue;
        }
        if !token.contains('/') {
            continue;
        }
        let path = Path::new(token);
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            parent.join(path)
        };
        if roots.iter().any(|r| inside(&lexical(&joined), r)) {
            return true;
        }
        let resolved = joined.canonicalize().ok();
        if resolved
            .as_ref()
            .is_some_and(|p| roots.iter().any(|r| inside(p, r)))
        {
            return true;
        }
        if assets
            .iter()
            .any(|asset| lower.contains(&asset.to_lowercase()))
            && resolved.is_none()
        {
            return true;
        }
    }
    false
}
fn check_output(
    value: &str,
    roots: &[PathBuf],
    assets: &[String],
    budget: &mut u64,
) -> OutputCheck {
    let mut out = OutputCheck {
        location: value.into(),
        state: "manual".into(),
        reason: "external_or_relative".into(),
        fingerprint: hash(&value),
    };
    if value.len() > 32768 || value.chars().any(char::is_control) {
        out.state = "blocked".into();
        out.reason = "invalid_path".into();
        return out;
    }
    let path = Path::new(value);
    if !local(path) {
        return out;
    }
    if roots.iter().any(|r| inside(&lexical(path), r)) {
        out.state = "blocked".into();
        out.reason = "temporary_output".into();
        return out;
    }
    let canonical = match path.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            out.state = "blocked".into();
            out.reason = "missing".into();
            return out;
        }
    };
    if !local(&canonical) || roots.iter().any(|r| inside(&canonical, r)) {
        out.state = "blocked".into();
        out.reason = "temporary_output".into();
        return out;
    }
    let meta = match fs::metadata(&canonical) {
        Ok(m) if m.is_file() => m,
        _ => {
            out.state = "blocked".into();
            out.reason = "not_file".into();
            return out;
        }
    };
    out.fingerprint = hash(&(
        normalize(&canonical.to_string_lossy()),
        meta.len(),
        meta.modified().ok(),
    ));
    let ext = canonical
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !["md", "txt", "html", "htm", "json", "csv"].contains(&ext.as_str()) {
        out.reason = "unsupported_format".into();
        return out;
    }
    if meta.len() > TEXT_LIMIT {
        out.reason = "too_large".into();
        return out;
    }
    if meta.len() > *budget {
        out.reason = "scan_budget".into();
        return out;
    }
    *budget -= meta.len();
    let bytes = match pack::read_bounded(&canonical, TEXT_LIMIT) {
        Ok(v) => v,
        Err(_) => {
            out.state = "blocked".into();
            out.reason = "unreadable".into();
            return out;
        }
    };
    let stable = path.canonicalize().ok().as_ref() == Some(&canonical)
        && fs::metadata(&canonical).ok().is_some_and(|after| {
            after.len() == meta.len() && after.modified().ok() == meta.modified().ok()
        })
        && bytes.len() as u64 == meta.len();
    if !stable {
        out.state = "blocked".into();
        out.reason = "changed".into();
        return out;
    }
    out.fingerprint = hash(&(out.fingerprint, &bytes));
    let text = match decode_text(&bytes) {
        Some(v) => v,
        None => {
            out.reason = "encoding".into();
            return out;
        }
    };
    if temporary_reference(
        &text,
        canonical.parent().unwrap_or(Path::new("")),
        roots,
        assets,
    ) {
        out.state = "blocked".into();
        out.reason = "temporary_reference".into();
        return out;
    }
    out.state = "ready".into();
    out.reason = "local_checked".into();
    out
}
impl Store {
    pub fn check_batch_outputs(&self, root: &Path, id: &str) -> Result<Verification> {
        let detail = self.batch_detail(id)?;
        if !["copied", "handed_off", "receipt_applied"].contains(&detail.batch.state.as_str()) {
            return Err(Error::InvalidBatch);
        }
        let mut roots = vec![root.canonicalize()?];
        if let Some(export) = &detail.batch.export_dir {
            roots.push(PathBuf::from(export));
            if let Ok(p) = Path::new(export).canonicalize() {
                roots.push(p)
            }
        }
        let assets = pack::asset_names(&detail)
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>();
        let mut budget = BATCH_BUDGET;
        let rows = detail
            .items
            .iter()
            .map(|e| {
                if e.result != "done" || e.disposition.is_some() {
                    return RowCheck {
                        reference: e.reference.clone(),
                        state: "pending".into(),
                        reason: "not_done".into(),
                        outputs: vec![],
                    };
                }
                let outputs = e
                    .outputs
                    .iter()
                    .map(|p| check_output(p, &roots, &assets, &mut budget))
                    .collect::<Vec<_>>();
                let (state, reason) = if let Some(p) = outputs.iter().find(|p| p.state == "blocked")
                {
                    ("blocked", p.reason.as_str())
                } else if let Some(p) = outputs.iter().find(|p| p.state == "manual") {
                    ("manual", p.reason.as_str())
                } else if outputs.is_empty() {
                    ("manual", "no_outputs")
                } else {
                    ("ready", "local_checked")
                };
                RowCheck {
                    reference: e.reference.clone(),
                    state: state.into(),
                    reason: reason.into(),
                    outputs,
                }
            })
            .collect::<Vec<_>>();
        let token = hash(&(
            serde_json::to_string(&detail)?,
            serde_json::to_string(&rows)?,
        ));
        Ok(Verification {
            batch_id: id.into(),
            rows,
            token,
        })
    }
    pub fn verify_batch_outputs(&mut self, root: &Path, id: &str) -> Result<Verification> {
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| {
            let report = self.check_batch_outputs(root, id)?;
            for row in &report.rows {
                self.connection.execute(
                    "UPDATE batch_items SET verify=?3 WHERE batch_id=?1 AND ref=?2",
                    params![
                        id,
                        row.reference,
                        match row.state.as_str() {
                            "ready" => "ok",
                            "blocked" => "blocked",
                            _ => "unverified",
                        }
                    ],
                )?;
            }
            self.connection.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![format!("batch_verification:{id}"),serde_json::to_string(&report)?])?;
            self.connection.execute("INSERT INTO events(ts,type,payload) VALUES(?1,'outputs_verified',?2)",params![chrono::Local::now().to_rfc3339(),serde_json::json!({"batch":id,"ready":report.rows.iter().filter(|r|r.state=="ready").count(),"blocked":report.rows.iter().filter(|r|r.state=="blocked").count()}).to_string()])?;
            Ok(report)
        })();
        match result {
            Ok(report) => {
                if let Err(e) = self.connection.execute_batch("COMMIT") {
                    let _ = self.connection.execute_batch("ROLLBACK");
                    return Err(e.into());
                }
                Ok(report)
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
    fn fixture(root: &Path) -> (Store, String) {
        let mut s = Store::open(&root.join("test.db")).unwrap();
        let mut ids = vec![];
        for (kind, html, png) in [
            (Kind::Text, Some("<p>original</p>".to_string()), None),
            (Kind::Image, None, Some(b"synthetic PNG fixture".to_vec())),
        ] {
            let i = s
                .add_capture(
                    root,
                    Capture {
                        kind,
                        text: "Original material".into(),
                        html,
                        png,
                        file: None,
                        note: "Own note".into(),
                        topic: "".into(),
                        source: Source::default(),
                        related_item_id: None,
                    },
                )
                .unwrap();
            ids.push(SelectedItem {
                id: i.id,
                expected_updated_at: i.updated_at,
            });
        }
        let d = s
            .seal_batch(
                root,
                &SealRequest {
                    items: ids,
                    title: "Verification fixture".into(),
                    instruction: "Summarize".into(),
                    template_id: None,
                    language: "en".into(),
                    purpose: "".into(),
                },
            )
            .unwrap();
        s.confirm_handoff(&d.batch.id).unwrap();
        (s, d.batch.id)
    }
    fn apply(s: &mut Store, id: &str, outputs: Vec<String>) {
        let input=serde_json::json!({"format":"context-receipt","version":"0.1","batch_id":id,"items":[{"ref":"I01","status":"done","outputs":outputs}]}).to_string();
        let p = s.preview_receipt(id, &input).unwrap();
        s.apply_receipt(id, &input, &p.token, false).unwrap();
    }
    #[test]
    fn classifications_and_no_mutation_for_checks() {
        let app = tempfile::tempdir().unwrap();
        let permanent = tempfile::tempdir().unwrap();
        let (mut s, id) = fixture(app.path());
        let file = permanent.path().join("result.md");
        fs::write(&file, "Verified result").unwrap();
        apply(&mut s, &id, vec![file.to_string_lossy().into()]);
        let before = s.batch_detail(&id).unwrap();
        let report = s.check_batch_outputs(app.path(), &id).unwrap();
        assert_eq!(report.rows[0].state, "ready");
        assert_eq!(report.rows[1].state, "pending");
        assert_eq!(
            serde_json::to_string(&before).unwrap(),
            serde_json::to_string(&s.batch_detail(&id).unwrap()).unwrap()
        );
        for (claim, state, reason) in [
            (
                permanent
                    .path()
                    .join("missing.md")
                    .to_string_lossy()
                    .to_string(),
                "blocked",
                "missing",
            ),
            (
                "https://example.test/result".into(),
                "manual",
                "external_or_relative",
            ),
            (
                "sandbox:/mnt/data/result.md".into(),
                "manual",
                "external_or_relative",
            ),
            (
                app.path()
                    .join("packs/result.md")
                    .to_string_lossy()
                    .to_string(),
                "blocked",
                "temporary_output",
            ),
        ] {
            apply(&mut s, &id, vec![claim]);
            let r = s.check_batch_outputs(app.path(), &id).unwrap();
            assert_eq!(r.rows[0].state, state);
            assert_eq!(r.rows[0].reason, reason);
        }
        apply(&mut s, &id, vec![]);
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].reason,
            "no_outputs"
        );
        assert_eq!(s.counts().unwrap().recycle, 0);
    }
    #[test]
    fn temporary_references_encoded_and_formal_copies() {
        let app = tempfile::tempdir().unwrap();
        let permanent = tempfile::tempdir().unwrap();
        let (mut s, id) = fixture(app.path());
        let file = permanent.path().join("result.md");
        let absolute = app
            .path()
            .join("assets/private.png")
            .to_string_lossy()
            .to_string();
        for text in [
            "![image](assets/I02.png)".into(),
            "<img src=\"assets%2FI02.png\">".into(),
            "assets&#47;I02.png".into(),
            "assets\\u002fI02.png".into(),
            format!("[local]({absolute})"),
            absolute
                .replace(':', "%3a")
                .replace('\\', "%5c")
                .replace('/', "%2f"),
        ] {
            fs::write(&file, text).unwrap();
            apply(&mut s, &id, vec![file.to_string_lossy().into()]);
            assert_eq!(
                s.check_batch_outputs(app.path(), &id).unwrap().rows[0].reason,
                "temporary_reference"
            );
        }
        fs::create_dir(permanent.path().join("assets")).unwrap();
        fs::write(permanent.path().join("assets/I02.png"), b"permanent copy").unwrap();
        fs::write(&file, "![image](assets/I02.png)").unwrap();
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].state,
            "ready"
        );
        let exported = permanent.path().join("export");
        fs::create_dir(&exported).unwrap();
        s.connection
            .execute(
                "UPDATE batches SET export_dir=?2 WHERE id=?1",
                params![id, exported.to_string_lossy()],
            )
            .unwrap();
        fs::write(
            &file,
            format!("{}", exported.join("assets/I02.png").display()),
        )
        .unwrap();
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].state,
            "blocked"
        );
    }
    #[test]
    fn limits_encoding_and_safe_decoder() {
        let app = tempfile::tempdir().unwrap();
        let permanent = tempfile::tempdir().unwrap();
        let (mut s, id) = fixture(app.path());
        let file = permanent.path().join("result.txt");
        let mut bytes = vec![0xff, 0xfe];
        for u in "Result without dependencies".encode_utf16() {
            bytes.extend(u.to_le_bytes())
        }
        fs::write(&file, bytes).unwrap();
        apply(&mut s, &id, vec![file.to_string_lossy().into()]);
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].state,
            "ready"
        );
        fs::write(&file, [0xff, 0xfe, 1]).unwrap();
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].reason,
            "encoding"
        );
        let f = fs::File::create(&file).unwrap();
        f.set_len(TEXT_LIMIT + 1).unwrap();
        drop(f);
        assert_eq!(
            s.check_batch_outputs(app.path(), &id).unwrap().rows[0].reason,
            "too_large"
        );
        let mut budget = 0;
        assert_eq!(
            check_output(file.to_str().unwrap(), &[], &[], &mut budget).reason,
            "too_large"
        );
        fs::write(&file, "text").unwrap();
        assert_eq!(
            check_output(file.to_str().unwrap(), &[], &[], &mut budget).reason,
            "scan_budget"
        );
        assert!(decode("%中文 &&&& &中; \\u中文").contains("中文"));
        assert_eq!(decode("&#x2f;assets%252fI02.png"), "/assets/I02.png");
        assert_eq!(decode(&"&".repeat(200000)).len(), 200000);
    }
    #[test]
    fn verification_recomputes_file_state_and_rolls_back_metadata() {
        let app = tempfile::tempdir().unwrap();
        let permanent = tempfile::tempdir().unwrap();
        let (mut s, id) = fixture(app.path());
        let file = permanent.path().join("result.md");
        fs::write(&file, "initial result").unwrap();
        apply(&mut s, &id, vec![file.to_string_lossy().into()]);
        let first = s.verify_batch_outputs(app.path(), &id).unwrap();
        let before = s.batch_detail(&id).unwrap();
        fs::write(&file, "assets/I02.png").unwrap();
        let changed = s.check_batch_outputs(app.path(), &id).unwrap();
        assert_ne!(first.token, changed.token);
        assert_eq!(changed.rows[0].state, "blocked");
        s.connection.execute_batch("CREATE TEMP TRIGGER verification_failure BEFORE INSERT ON events WHEN NEW.type='outputs_verified' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(s.verify_batch_outputs(app.path(), &id).is_err());
        let verify: String = s
            .connection
            .query_row(
                "SELECT verify FROM batch_items WHERE batch_id=?1 AND ref='I01'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(verify, "ok");
        s.connection
            .execute_batch("DROP TRIGGER verification_failure")
            .unwrap();
        s.verify_batch_outputs(app.path(), &id).unwrap();
        let verify: String = s
            .connection
            .query_row(
                "SELECT verify FROM batch_items WHERE batch_id=?1 AND ref='I01'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(verify, "blocked");
        assert_eq!(
            serde_json::to_string(&before).unwrap(),
            serde_json::to_string(&s.batch_detail(&id).unwrap()).unwrap()
        );
        assert_eq!(s.counts().unwrap().recycle, 0);
    }
}
