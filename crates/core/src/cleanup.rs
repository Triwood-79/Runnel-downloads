//! Explicit cleanup with recycled copies before database commit and guarded finalization.
use crate::{
    Error, Result, Store,
    batches::{BatchDetail, tombstone_item},
    pack,
    verification::Verification,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CleanupSelection {
    pub clean_refs: Vec<String>,
    pub manual_refs: Vec<String>,
    pub return_refs: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPreview {
    pub batch_id: String,
    pub token: String,
    pub cleaned: usize,
    pub returned: usize,
    pub file_count: usize,
    pub bytes: u64,
    pub report: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub id: String,
    pub batch_id: String,
    pub content: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupState {
    pub verification: Option<Verification>,
    pub reports: Vec<CleanupReport>,
    pub pending_jobs: usize,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupOutcome {
    pub detail: BatchDetail,
    pub pending_jobs: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct OwnedFile {
    base: String,
    relative: String,
    role: String,
    fingerprint: String,
    size: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct OwnedDirectory {
    base: String,
    role: String,
}
fn blocked<T>(code: &str) -> Result<T> {
    Err(Error::CleanupBlocked(code.into()))
}
fn digest(v: &impl Hash) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn fingerprint(path: &Path) -> Result<(String, u64)> {
    let mut f = fs::File::open(path)?;
    let before = f.metadata()?;
    if !before.is_file() || before.len() > 256 * 1024 * 1024 {
        return blocked("unsafe_files");
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    before.len().hash(&mut h);
    before.modified().ok().hash(&mut h);
    let mut buf = [0u8; 65536];
    let mut size = 0;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > 256 * 1024 * 1024 {
            return blocked("unsafe_files");
        }
        h.write(&buf[..n]);
    }
    let after = fs::metadata(path)?;
    if size != before.len()
        || after.len() != before.len()
        || after.modified().ok() != before.modified().ok()
    {
        return blocked("changed");
    }
    Ok((format!("{:016x}", h.finish()), size))
}
fn generated_asset(value: &str) -> bool {
    let p = Path::new(value);
    let v = p.components().collect::<Vec<_>>();
    if v.len() != 2 || v[0].as_os_str() != "assets" {
        return false;
    }
    let name = v[1].as_os_str().to_string_lossy();
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    stem.starts_with('I')
        && stem.len() > 1
        && stem[1..].bytes().all(|c| c.is_ascii_digit())
        && ["png", "html"].contains(&ext)
}
fn pack_name(name: &str, id: &str) -> bool {
    name == id
        || name
            .strip_prefix(&format!("{id}-r"))
            .is_some_and(|v| v.len() == 26 && ulid::Ulid::from_string(v).is_ok())
}
fn safe_base(root: &Path, id: &str, base: &Path, role: &str) -> bool {
    if base.canonicalize().ok().as_deref() != Some(base) {
        return false;
    }
    match role {
        "capture" => base == root.join("assets"),
        "pack" => {
            base.parent() == Some(root.join("packs").as_path())
                && base
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| pack_name(n, id))
        }
        "export" => base.file_name().and_then(|s| s.to_str()) == Some(id),
        "recovery" => {
            base.parent() == Some(root.join("cleanup-staging").as_path())
                && base
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| ulid::Ulid::from_string(s).is_ok())
        }
        _ => false,
    }
}
fn safe_file(root: &Path, id: &str, file: &OwnedFile) -> Result<PathBuf> {
    let base = Path::new(&file.base);
    if !safe_base(root, id, base, &file.role) {
        return blocked("unsafe_files");
    }
    let relative = Path::new(&file.relative);
    let valid = if file.role == "recovery" {
        relative.components().count() == 1
            && (file.relative == "restore-map.json"
                || file.relative.len() == 4 && file.relative.bytes().all(|b| b.is_ascii_digit()))
    } else if file.role == "capture" {
        relative.components().count() == 1
            && relative
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| ulid::Ulid::from_string(s).is_ok())
            && relative
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| ["png", "html"].contains(&s))
    } else {
        [
            "context.md",
            "context.chat.md",
            "manifest.json",
            "receipt.json",
        ]
        .contains(&file.relative.as_str())
            || generated_asset(&file.relative)
    };
    if !valid {
        return blocked("unsafe_files");
    }
    let path = base.join(relative);
    if path.canonicalize().ok().as_ref() != Some(&path) || !path.is_file() {
        return blocked("unsafe_files");
    }
    Ok(path)
}
fn inspect_pack(
    root: &Path,
    id: &str,
    base: &Path,
    role: &str,
    files: &mut Vec<OwnedFile>,
    directories: &mut Vec<OwnedDirectory>,
) -> Result<()> {
    if !safe_base(root, id, base, role) {
        return blocked("unsafe_files");
    }
    let manifest_path = base.join("manifest.json");
    if manifest_path.canonicalize().ok().as_ref() != Some(&manifest_path) {
        return blocked("unsafe_files");
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&pack::read_bounded(&manifest_path, 256 * 1024 * 1024)?)?;
    if manifest["format"] != "context-pack"
        || manifest["batch_id"] != id
        || manifest["generator"]["name"] != "Reservoir"
    {
        return blocked("unsafe_files");
    }
    let mut allowed = HashSet::from([
        "context.md".to_string(),
        "context.chat.md".to_string(),
        "manifest.json".to_string(),
        "receipt.json".to_string(),
    ]);
    for item in manifest["items"].as_array().ok_or(Error::InvalidBatch)? {
        for asset in item["assets"].as_array().ok_or(Error::InvalidBatch)? {
            let asset = asset.as_str().ok_or(Error::InvalidBatch)?;
            if !generated_asset(asset) {
                return blocked("unsafe_files");
            }
            allowed.insert(asset.replace('\\', "/"));
        }
    }
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "assets" {
            let assets = entry.path();
            if assets.canonicalize().ok().as_ref() != Some(&assets) || !assets.is_dir() {
                return blocked("unsafe_files");
            }
            for a in fs::read_dir(assets)? {
                let a = a?;
                let relative = format!("assets/{}", a.file_name().to_string_lossy());
                if !allowed.contains(&relative) {
                    return blocked("unknown_files");
                }
                files.push(OwnedFile {
                    base: base.to_string_lossy().into(),
                    relative,
                    role: role.into(),
                    fingerprint: String::new(),
                    size: 0,
                });
            }
        } else {
            if !allowed.contains(&name) {
                return blocked("unknown_files");
            }
            files.push(OwnedFile {
                base: base.to_string_lossy().into(),
                relative: name,
                role: role.into(),
                fingerprint: String::new(),
                size: 0,
            });
        }
    }
    directories.push(OwnedDirectory {
        base: base.to_string_lossy().into(),
        role: role.into(),
    });
    Ok(())
}
fn plain(value: &str) -> String {
    value.replace(['\r', '\n'], " ").replace('|', "\\|")
}
fn report(detail: &BatchDetail, operation: &str, status: &str, time: &str) -> String {
    let zh = detail.batch.language == "zh-CN";
    let mut out = format!(
        "# Runnel cleanup report\n\nBatch: {}\nOperation: {}\nStatus: {}\nTime: {}\n\n",
        detail.batch.id, operation, status, time
    );
    out += if zh {
        "| 引用 | 来源标题 | 结果 | 去向 | 成果位置 |\n|---|---|---|---|---|\n"
    } else {
        "| Ref | Source title | Result | Disposition | Outputs |\n|---|---|---|---|---|\n"
    };
    for e in &detail.items {
        let disposition = e.disposition.as_deref().unwrap_or("retained");
        let disposition = if zh {
            match disposition {
                "cleaned" => "已清理",
                "returned" => "退回收集箱",
                _ => "继续保留",
            }
        } else {
            disposition
        };
        out += &format!(
            "| {} | {} | {} | {} | {} |\n",
            e.reference,
            plain(&e.item.source.title),
            e.result,
            disposition,
            plain(&e.outputs.join("; "))
        );
    }
    out += if zh {
        "\n引用的用户原文件未删除。回收副本保留于系统回收站。\n"
    } else {
        "\nReferenced user originals were retained. Recovery copies are in the system recycle bin.\n"
    };
    out
}
struct NewFolder {
    path: PathBuf,
    keep: bool,
}
impl NewFolder {
    fn create(path: PathBuf) -> Result<Self> {
        fs::create_dir(&path)?;
        Ok(Self { path, keep: false })
    }
}
impl Drop for NewFolder {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
impl Store {
    pub fn cleanup_reports(&self, id: &str) -> Result<Vec<CleanupReport>> {
        self.batch(id)?;
        let mut q=self.connection.prepare("SELECT id,batch_id,content,updated_at FROM cleanup_reports WHERE batch_id=?1 ORDER BY updated_at DESC,id DESC")?;
        Ok(q.query_map([id], |r| {
            Ok(CleanupReport {
                id: r.get(0)?,
                batch_id: r.get(1)?,
                content: r.get(2)?,
                updated_at: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    pub fn note_report_copied(&self, id: &str, report_id: &str) -> Result<()> {
        self.connection.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'cleanup_report_copied',?2)",
            params![
                chrono::Local::now().to_rfc3339(),
                serde_json::json!({"batch":id,"report":report_id}).to_string()
            ],
        )?;
        Ok(())
    }
    pub fn cleanup_state(&self, root: &Path, id: &str) -> Result<CleanupState> {
        let d = self.batch_detail(id)?;
        let verification = if d.batch.state == "closed" {
            None
        } else {
            Some(self.check_batch_outputs(root, id)?)
        };
        let mut q=self.connection.prepare("SELECT id,batch_id,content,updated_at FROM cleanup_reports WHERE batch_id=?1 ORDER BY updated_at DESC,id DESC")?;
        let reports = q
            .query_map([id], |r| {
                Ok(CleanupReport {
                    id: r.get(0)?,
                    batch_id: r.get(1)?,
                    content: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let pending_jobs = self.connection.query_row(
            "SELECT COUNT(*) FROM cleanup_jobs WHERE batch_id=?1 AND state='pending'",
            [id],
            |r| r.get::<_, i64>(0),
        )? as usize;
        Ok(CleanupState {
            verification,
            reports,
            pending_jobs,
        })
    }
    fn cleanup_plan(
        &self,
        root: &Path,
        id: &str,
        selection: &CleanupSelection,
    ) -> Result<(
        CleanupPreview,
        Vec<OwnedFile>,
        Vec<OwnedDirectory>,
        BatchDetail,
    )> {
        let root = root.canonicalize()?;
        let mut detail = self.batch_detail(id)?;
        if detail.batch.state != "receipt_applied" {
            return blocked("results_required");
        }
        if self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM cleanup_jobs WHERE batch_id=?1 AND state='pending')",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return blocked("pending");
        }
        let clean = selection.clean_refs.iter().collect::<HashSet<_>>();
        let returned = selection.return_refs.iter().collect::<HashSet<_>>();
        let manual = selection.manual_refs.iter().collect::<HashSet<_>>();
        if clean.len() != selection.clean_refs.len()
            || returned.len() != selection.return_refs.len()
            || manual.len() != selection.manual_refs.len()
            || clean.is_empty() && returned.is_empty()
        {
            return blocked("selection");
        }
        if clean.iter().any(|r| returned.contains(r)) || manual.iter().any(|r| !clean.contains(r)) {
            return blocked("selection");
        }
        let verification = self.check_batch_outputs(&root, id)?;
        if verification
            .rows
            .iter()
            .any(|r| ["temporary_reference", "temporary_output"].contains(&r.reason.as_str()))
        {
            return blocked("temporary_dependency");
        }
        for reference in clean.iter().chain(returned.iter()) {
            let e = detail
                .items
                .iter()
                .find(|e| &e.reference == *reference && e.disposition.is_none())
                .ok_or(Error::InvalidBatch)?;
            if clean.contains(reference) {
                let row = verification
                    .rows
                    .iter()
                    .find(|r| &r.reference == *reference)
                    .ok_or(Error::InvalidBatch)?;
                if e.result != "done" || row.state == "blocked" {
                    return blocked("blocked_output");
                }
                if row.state == "manual" && !manual.contains(reference) {
                    return blocked("manual_required");
                }
            } else if e.result == "done" {
                return blocked("selection");
            }
        }
        let mut files = vec![];
        let mut directories = vec![];
        let parent = root.join("packs");
        if parent.canonicalize().ok().as_ref() != Some(&parent) {
            return blocked("unsafe_files");
        }
        for entry in fs::read_dir(&parent)? {
            let entry = entry?;
            if entry.file_name().to_str().is_some_and(|n| pack_name(n, id)) {
                inspect_pack(
                    &root,
                    id,
                    &entry.path(),
                    "pack",
                    &mut files,
                    &mut directories,
                )?;
            }
        }
        let history: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key=?1",
                [format!("batch_export_history:{id}")],
                |r| r.get(0),
            )
            .optional()?;
        let mut exports: Vec<String> = history
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default();
        if let Some(p) = &detail.batch.export_dir {
            exports.push(p.clone())
        }
        exports.sort();
        exports.dedup();
        for export in exports {
            let path = PathBuf::from(export);
            if path.exists() {
                inspect_pack(&root, id, &path, "export", &mut files, &mut directories)?;
            }
        }
        let recovery = root.join("cleanup-staging");
        if recovery.exists() {
            if recovery.canonicalize().ok().as_ref() != Some(&recovery) {
                return blocked("unsafe_files");
            }
            for entry in fs::read_dir(&recovery)? {
                let entry = entry?;
                let base = entry.path();
                if !base.is_dir() {
                    return blocked("unknown_files");
                }
                let marker = base.join("restore-map.json");
                if !marker.exists() {
                    if fs::read_dir(&base)?.next().is_some() {
                        return blocked("unknown_files");
                    }
                    continue;
                }
                if !safe_base(&root, id, &base, "recovery")
                    || marker.canonicalize().ok().as_ref() != Some(&marker)
                {
                    return blocked("unsafe_files");
                }
                let value: serde_json::Value =
                    serde_json::from_slice(&pack::read_bounded(&marker, 8 * 1024 * 1024)?)?;
                if value["format"] != "reservoir-cleanup-recovery" {
                    return blocked("unknown_files");
                }
                if value["batch_id"] != id {
                    continue;
                }
                for child in fs::read_dir(&base)? {
                    let child = child?;
                    files.push(OwnedFile {
                        base: base.to_string_lossy().into(),
                        relative: child.file_name().to_string_lossy().into(),
                        role: "recovery".into(),
                        fingerprint: String::new(),
                        size: 0,
                    });
                }
                directories.push(OwnedDirectory {
                    base: base.to_string_lossy().into(),
                    role: "recovery".into(),
                });
            }
        }
        for e in &detail.items {
            if !clean.contains(&e.reference) {
                continue;
            }
            for stored in [&e.item.image_path, &e.item.html_path]
                .into_iter()
                .flatten()
            {
                let path = pack::owned_asset(&root, stored)?;
                let expected = root.join(stored);
                if path != expected {
                    return blocked("unsafe_files");
                }
                files.push(OwnedFile {
                    base: root.join("assets").to_string_lossy().into(),
                    relative: path
                        .file_name()
                        .ok_or(Error::InvalidBatch)?
                        .to_string_lossy()
                        .into(),
                    role: "capture".into(),
                    fingerprint: String::new(),
                    size: 0,
                });
            }
        }
        files.sort_by(|a, b| (&a.base, &a.relative).cmp(&(&b.base, &b.relative)));
        files.dedup_by(|a, b| a.base == b.base && a.relative == b.relative);
        directories.sort_by(|a, b| a.base.cmp(&b.base));
        directories.dedup_by(|a, b| a.base == b.base);
        if files.len() > 4096 {
            return blocked("too_large");
        }
        let mut total = 0u64;
        for file in &mut files {
            let p = safe_file(&root, id, file)?;
            let (hash, size) = fingerprint(&p)?;
            file.fingerprint = hash;
            file.size = size;
            total = total.checked_add(size).ok_or(Error::InvalidBatch)?;
            if total > 1024 * 1024 * 1024 {
                return blocked("too_large");
            }
        }
        // A user file reference is never an owned cleanup candidate, even inside a pack.
        let mut q = self
            .connection
            .prepare("SELECT file_path FROM items WHERE file_path IS NOT NULL")?;
        let originals = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for original in originals {
            if let Ok(original) = Path::new(&original).canonicalize() {
                if files
                    .iter()
                    .any(|f| Path::new(&f.base).join(&f.relative) == original)
                {
                    return blocked("original_reference");
                }
            }
        }
        let token = digest(&(
            serde_json::to_string(&detail)?,
            verification.token,
            serde_json::to_string(selection)?,
            serde_json::to_string(&files)?,
        ));
        for e in &mut detail.items {
            let disposition = if clean.contains(&e.reference) {
                Some("cleaned")
            } else if returned.contains(&e.reference) {
                Some("returned")
            } else {
                None
            };
            if let Some(disposition) = disposition {
                e.item = tombstone_item(
                    &e.reference,
                    match e.item.kind {
                        crate::capture::Kind::Image => "image",
                        crate::capture::Kind::File => "file",
                        crate::capture::Kind::Note => "note",
                        _ => "text",
                    },
                    &e.item.source.title,
                );
                e.disposition = Some(disposition.into());
            }
        }
        let preview = CleanupPreview {
            batch_id: id.into(),
            token,
            cleaned: clean.len(),
            returned: returned.len(),
            file_count: files.len(),
            bytes: total,
            report: report(
                &detail,
                "preview",
                "preview",
                &chrono::Local::now().to_rfc3339(),
            ),
        };
        Ok((preview, files, directories, detail))
    }
    pub fn preview_cleanup(
        &self,
        root: &Path,
        id: &str,
        selection: &CleanupSelection,
    ) -> Result<CleanupPreview> {
        Ok(self.cleanup_plan(root, id, selection)?.0)
    }
    pub fn apply_cleanup(
        &mut self,
        root: &Path,
        id: &str,
        selection: &CleanupSelection,
        token: &str,
        recycle: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<CleanupOutcome> {
        let root = root.canonicalize()?;
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let mut replacement: Option<NewFolder> = None;
        let result = (|| {
            let (preview, files, directories, mut next) =
                self.cleanup_plan(&root, id, selection)?;
            if preview.token != token {
                return Err(Error::StaleReceipt);
            }
            let before = self.batch_detail(id)?;
            let op = ulid::Ulid::new().to_string();
            let time = chrono::Local::now().to_rfc3339();
            let staging = root.join("cleanup-staging");
            fs::create_dir_all(&staging)?;
            if staging.canonicalize()? != staging {
                return blocked("unsafe_files");
            }
            let mut envelope = NewFolder::create(staging.join(&op))?;
            let recovery_map = serde_json::json!({"format":"reservoir-cleanup-recovery","batch_id":id,"operation":op,"files":files});
            pack::write_new(
                &envelope.path.join("restore-map.json"),
                serde_json::to_vec_pretty(&recovery_map)?.as_slice(),
            )?;
            for (n, file) in files.iter().enumerate() {
                let source = safe_file(&root, id, file)?;
                if fingerprint(&source)?.0 != file.fingerprint {
                    return Err(Error::StaleReceipt);
                }
                let copy = envelope.path.join(format!("{n:04}"));
                fs::copy(&source, &copy)?;
                fs::OpenOptions::new().write(true).open(&copy)?.sync_all()?;
                if fingerprint(&source)?.0 != file.fingerprint
                    || fs::metadata(&copy)?.len() != file.size
                {
                    return Err(Error::StaleReceipt);
                }
            }
            if next.items.iter().any(|e| e.disposition.is_none()) {
                let name = format!("{id}-r{}", ulid::Ulid::new());
                next.batch.pack_dir = format!("packs/{name}");
                next.batch.export_dir = None;
                let new = NewFolder::create(root.join("packs").join(&name))?;
                pack::build(&root, &new.path, &next)?;
                replacement = Some(new);
            }
            for e in before.items.iter().filter(|e| {
                selection.clean_refs.contains(&e.reference)
                    || selection.return_refs.contains(&e.reference)
            }) {
                let disposition = if selection.clean_refs.contains(&e.reference) {
                    "cleaned"
                } else {
                    "returned"
                };
                if disposition == "cleaned" {
                    if self.connection.execute(
                        "DELETE FROM items WHERE id=?1 AND batch_id=?2 AND status='batched'",
                        params![e.item.id, id],
                    )? != 1
                    {
                        return Err(Error::StaleReceipt);
                    }
                    self.connection.execute(
                        "UPDATE items SET related_item_id=NULL WHERE related_item_id=?1",
                        [&e.item.id],
                    )?;
                } else {
                    let context = serde_json::json!({"batchId":id,"ref":e.reference,"status":e.result,"note":e.result_note,"outputs":e.outputs});
                    if self.connection.execute("UPDATE items SET status='inbox',batch_id=NULL,return_context=?2,updated_at=?3 WHERE id=?1 AND status='batched' AND batch_id=?4",params![e.item.id,context.to_string(),time,id])?!=1{return Err(Error::StaleReceipt)}
                }
                let kind = match e.item.kind {
                    crate::capture::Kind::Image => "image",
                    crate::capture::Kind::File => "file",
                    crate::capture::Kind::Note => "note",
                    _ => "text",
                };
                if self.connection.execute("UPDATE batch_items SET item_id=NULL,frozen_item=NULL,disposition=?3,tomb_kind=?4,tomb_title=?5 WHERE batch_id=?1 AND ref=?2 AND disposition IS NULL",params![id,e.reference,disposition,kind,e.item.source.title])?!=1{return Err(Error::StaleReceipt)}
            }
            self.connection.execute(
                "UPDATE batches SET pack_dir=?2,export_dir=NULL WHERE id=?1",
                params![id, next.batch.pack_dir],
            )?;
            self.connection.execute("INSERT INTO cleanup_jobs(id,batch_id,files,directories,created_at) VALUES(?1,?2,?3,?4,?5)",params![op,id,serde_json::to_string(&files)?,serde_json::to_string(&directories)?,time])?;
            let content = report(&next, &op, "pending", &time);
            self.connection.execute(
                "INSERT INTO cleanup_reports(id,batch_id,content,updated_at) VALUES(?1,?2,?3,?4)",
                params![op, id, content, time],
            )?;
            self.connection.execute("INSERT INTO events(ts,type,payload) VALUES(?1,'batch_cleanup_committed',?2)",params![time,serde_json::json!({"batch":id,"cleaned":selection.clean_refs,"returned":selection.return_refs,"operation":op}).to_string()])?;
            recycle(&envelope.path)?;
            if envelope.path.exists() {
                return blocked("recycle_failed");
            }
            envelope.keep = true;
            Ok(())
        })();
        if let Err(e) = result {
            let _ = self.connection.execute_batch("ROLLBACK");
            return Err(e);
        }
        if let Err(e) = self.connection.execute_batch("COMMIT") {
            let _ = self.connection.execute_batch("ROLLBACK");
            return Err(e.into());
        }
        if let Some(mut new) = replacement {
            new.keep = true;
        }
        // Finalization is recoverable. Failed removals remain pending; don't undo committed results.
        let _ = self.finish_cleanup_jobs(&root, Some(id));
        let pending_jobs = self.cleanup_state(&root, id)?.pending_jobs;
        Ok(CleanupOutcome {
            detail: self.batch_detail(id)?,
            pending_jobs,
        })
    }
    pub fn finish_cleanup_jobs(&mut self, root: &Path, batch: Option<&str>) -> Result<usize> {
        let root = root.canonicalize()?;
        let mut q=self.connection.prepare("SELECT id,batch_id,files,directories FROM cleanup_jobs WHERE state='pending' AND (?1 IS NULL OR batch_id=?1) ORDER BY created_at,id")?;
        let jobs = q
            .query_map([batch], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(q);
        let mut completed = 0;
        for (op, id, files, dirs) in jobs {
            let files: Vec<OwnedFile> = serde_json::from_str(&files)?;
            let dirs: Vec<OwnedDirectory> = serde_json::from_str(&dirs)?;
            let mut remaining = vec![];
            for file in files {
                let path = Path::new(&file.base).join(&file.relative);
                if !path.exists() {
                    continue;
                }
                let safe = safe_file(&root, &id, &file).and_then(|p| {
                    if fingerprint(&p)?.0 != file.fingerprint {
                        return blocked("changed");
                    }
                    fs::remove_file(p)?;
                    Ok(())
                });
                if safe.is_err() {
                    remaining.push(file)
                }
            }
            let mut pending_dirs = vec![];
            for dir in dirs {
                let base = Path::new(&dir.base);
                if !base.exists() {
                    continue;
                }
                if !safe_base(&root, &id, base, &dir.role) {
                    pending_dirs.push(dir);
                    continue;
                }
                let assets = base.join("assets");
                if assets.exists() {
                    let _ = fs::remove_dir(&assets);
                }
                if fs::remove_dir(base).is_err() {
                    pending_dirs.push(dir)
                }
            }
            self.connection.execute(
                "UPDATE cleanup_jobs SET files=?2,directories=?3 WHERE id=?1",
                params![
                    op,
                    serde_json::to_string(&remaining)?,
                    serde_json::to_string(&pending_dirs)?
                ],
            )?;
            if !remaining.is_empty() || !pending_dirs.is_empty() {
                continue;
            }
            let content: String = self.connection.query_row(
                "SELECT content FROM cleanup_reports WHERE id=?1",
                [&op],
                |r| r.get(0),
            )?;
            let content = content.replacen("Status: pending", "Status: complete", 1);
            self.connection.execute(
                "UPDATE cleanup_reports SET content=?2 WHERE id=?1",
                params![op, content],
            )?;
            let parent = root.join("reports");
            fs::create_dir_all(&parent)?;
            if parent.canonicalize()? != parent {
                continue;
            }
            let file = parent.join(format!("{id}-{op}-cleanup.md"));
            if file.exists() {
                if file.canonicalize().ok().as_ref() != Some(&file)
                    || pack::read_bounded(&file, 8 * 1024 * 1024).ok().as_deref()
                        != Some(content.as_bytes())
                {
                    continue;
                }
            } else {
                let temporary = parent.join(format!(".{op}-{}.tmp", ulid::Ulid::new()));
                pack::write_new(&temporary, content.as_bytes())?;
                if let Err(e) = fs::hard_link(&temporary, &file) {
                    let _ = fs::remove_file(temporary);
                    return Err(e.into());
                }
                let _ = fs::remove_file(&temporary);
            }
            let tx = self.connection.transaction()?;
            tx.execute(
                "UPDATE cleanup_jobs SET state='complete' WHERE id=?1",
                [&op],
            )?;
            tx.execute("UPDATE batches SET state='closed',closed_at=?2,handoff_token=NULL WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM batch_items WHERE batch_id=?1 AND disposition IS NULL) AND NOT EXISTS(SELECT 1 FROM cleanup_jobs WHERE batch_id=?1 AND state='pending')",params![id,chrono::Local::now().to_rfc3339()])?;
            tx.execute(
                "INSERT INTO events(ts,type,payload) VALUES(?1,'batch_cleanup_finalized',?2)",
                params![
                    chrono::Local::now().to_rfc3339(),
                    serde_json::json!({"batch":id,"operation":op}).to_string()
                ],
            )?;
            tx.commit()?;
            completed += 1;
        }
        Ok(completed)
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
    struct Fixture {
        app: tempfile::TempDir,
        _formal: tempfile::TempDir,
        trash: tempfile::TempDir,
        store: Store,
        id: String,
        original: PathBuf,
        output: PathBuf,
    }
    fn fixture() -> Fixture {
        let app = tempfile::tempdir().unwrap();
        let formal = tempfile::tempdir().unwrap();
        let trash = tempfile::tempdir().unwrap();
        let original = formal.path().join("user-original.txt");
        fs::write(&original, "Never remove this user file").unwrap();
        let output = formal.path().join("result.md");
        fs::write(&output, "Independent result").unwrap();
        let mut store = Store::open(&app.path().join("test.db")).unwrap();
        let mut selected = vec![];
        for (n, kind) in [
            (1, Kind::Text),
            (2, Kind::Image),
            (3, Kind::File),
            (4, Kind::Text),
        ] {
            let i = store
                .add_capture(
                    app.path(),
                    Capture {
                        kind,
                        text: format!("Original body {n}"),
                        html: if n == 1 {
                            Some("<p>Original HTML 1</p>".into())
                        } else {
                            None
                        },
                        png: if n == 2 {
                            Some(b"synthetic image bytes".to_vec())
                        } else {
                            None
                        },
                        file: if n == 3 { Some(original.clone()) } else { None },
                        note: format!("Own note {n}"),
                        topic: "".into(),
                        source: Source {
                            title: format!("Source {n}"),
                            ..Default::default()
                        },
                        related_item_id: None,
                    },
                )
                .unwrap();
            selected.push(SelectedItem {
                id: i.id,
                expected_updated_at: i.updated_at,
            });
        }
        let d = store
            .seal_batch(
                app.path(),
                &SealRequest {
                    items: selected,
                    title: "Cleanup fixture".into(),
                    instruction: "Summarize".into(),
                    template_id: None,
                    language: "zh-CN".into(),
                    purpose: "".into(),
                },
            )
            .unwrap();
        let id = d.batch.id;
        store
            .edit_batch_request(app.path(), &id, "Summarize", "Summarize revised")
            .unwrap();
        store.confirm_handoff(&id).unwrap();
        let input=serde_json::json!({"format":"context-receipt","version":"0.1","batch_id":id,"items":[{"ref":"I01","status":"done","summary":"Saved result","outputs":[output.to_string_lossy()]},{"ref":"I02","status":"failed","reason":"Read the image again"},{"ref":"I03","status":"done","summary":"User file processed","outputs":[]}]}).to_string();
        let preview = store.preview_receipt(&id, &input).unwrap();
        store
            .apply_receipt(&id, &input, &preview.token, false)
            .unwrap();
        Fixture {
            app,
            _formal: formal,
            trash,
            store,
            id,
            original,
            output,
        }
    }
    fn selection() -> CleanupSelection {
        CleanupSelection {
            clean_refs: vec!["I01".into(), "I03".into()],
            manual_refs: vec!["I03".into()],
            return_refs: vec!["I02".into()],
        }
    }
    fn recycle_to(envelope: &Path, trash: &Path) -> Result<()> {
        fs::rename(envelope, trash.join(envelope.file_name().unwrap()))?;
        Ok(())
    }
    #[test]
    fn partial_cleanup_returns_original_material_removes_raw_snapshots_and_preserves_user_file() {
        let mut f = fixture();
        let before = f.store.batch_detail(&f.id).unwrap();
        let old = f.store.batch_pack_directory(f.app.path(), &f.id).unwrap();
        let s = selection();
        let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
        assert_eq!(p.cleaned, 2);
        assert_eq!(p.returned, 1);
        assert!(!p.report.contains("Original body"));
        let out = f
            .store
            .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |p| {
                recycle_to(p, f.trash.path())
            })
            .unwrap();
        assert_eq!(out.pending_jobs, 0);
        assert_ne!(out.detail.batch.state, "closed");
        assert_eq!(out.detail.items[0].disposition.as_deref(), Some("cleaned"));
        assert_eq!(out.detail.items[1].disposition.as_deref(), Some("returned"));
        for e in &out.detail.items[..3] {
            assert!(e.item.content_text.is_empty());
            assert!(e.item.content_md.is_empty());
            assert!(e.item.note.is_empty());
            assert!(e.item.file_path.is_none());
            assert!(e.item.image_path.is_none());
            assert!(e.item.source.file.is_empty());
        }
        assert!(!old.exists());
        assert!(!f.app.path().join("packs").join(&f.id).exists());
        let fresh = f.store.batch_pack_directory(f.app.path(), &f.id).unwrap();
        let text = fs::read_to_string(fresh.join("context.md")).unwrap();
        assert!(!text.contains("Original body 1"));
        assert!(!text.contains("Own note 1"));
        assert!(text.contains("Original body 4"));
        let manifest = fs::read_to_string(fresh.join("manifest.json")).unwrap();
        assert!(!manifest.contains("Original body 1"));
        assert!(!manifest.contains("Own note 1"));
        assert!(manifest.contains("disposition"));
        let returned = f.store.item(&before.items[1].item.id).unwrap().unwrap();
        assert_eq!(returned.note, "Own note 2");
        assert_eq!(
            returned.return_context.as_ref().unwrap()["note"],
            "Read the image again"
        );
        assert!(f.app.path().join(returned.image_path.unwrap()).exists());
        assert!(f.store.item(&before.items[0].item.id).unwrap().is_none());
        assert_eq!(
            fs::read_to_string(&f.original).unwrap(),
            "Never remove this user file"
        );
        assert_eq!(
            f.store
                .cleanup_state(f.app.path(), &f.id)
                .unwrap()
                .reports
                .len(),
            1
        );
        assert_eq!(f.store.counts().unwrap().recycle, 0);
        let s = CleanupSelection {
            return_refs: vec!["I04".into()],
            ..Default::default()
        };
        let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
        let out = f
            .store
            .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |p| {
                recycle_to(p, f.trash.path())
            })
            .unwrap();
        assert_eq!(out.detail.batch.state, "closed");
        assert!(!fresh.exists());
        assert_eq!(
            f.store
                .cleanup_state(f.app.path(), &f.id)
                .unwrap()
                .reports
                .len(),
            2
        );
        assert!(f.original.exists());
        assert!(f.output.exists());
    }
    #[test]
    fn blockers_manual_ack_and_staleness_never_recycle() {
        let mut f = fixture();
        let mut s = selection();
        s.manual_refs.clear();
        assert!(
            matches!(f.store.preview_cleanup(f.app.path(),&f.id,&s),Err(Error::CleanupBlocked(v))if v=="manual_required")
        );
        s = selection();
        fs::write(&f.output, "assets/I02.png").unwrap();
        assert!(
            matches!(f.store.preview_cleanup(f.app.path(),&f.id,&s),Err(Error::CleanupBlocked(v))if v=="temporary_dependency")
        );
        fs::write(&f.output, "Independent result").unwrap();
        let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
        fs::write(&f.output, "Changed independent result").unwrap();
        assert!(matches!(
            f.store
                .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |_| panic!(
                    "must not recycle stale plan"
                )),
            Err(Error::StaleReceipt)
        ));
        let pack = f.store.batch_pack_directory(f.app.path(), &f.id).unwrap();
        fs::write(pack.join("my-output.txt"), "User added file").unwrap();
        assert!(
            matches!(f.store.preview_cleanup(f.app.path(),&f.id,&s),Err(Error::CleanupBlocked(v))if v=="unknown_files")
        );
        assert_eq!(
            fs::read_to_string(pack.join("my-output.txt")).unwrap(),
            "User added file"
        );
        assert!(
            f.store
                .batch_detail(&f.id)
                .unwrap()
                .items
                .iter()
                .all(|e| e.disposition.is_none())
        );
    }
    #[test]
    fn recycle_event_and_commit_failures_preserve_originals() {
        for failure in ["recycle", "event", "commit"] {
            let mut f = fixture();
            let s = selection();
            let before = f.store.batch_detail(&f.id).unwrap();
            let pack = f.store.batch_pack_directory(f.app.path(), &f.id).unwrap();
            let raw = fs::read(pack.join("context.md")).unwrap();
            let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
            if failure == "event" {
                f.store.connection.execute_batch("CREATE TEMP TRIGGER cleanup_event_failure BEFORE INSERT ON events WHEN NEW.type='batch_cleanup_committed' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
            }
            if failure == "commit" {
                f.store.connection.execute_batch("CREATE TABLE commit_parent(id INTEGER PRIMARY KEY);CREATE TABLE commit_child(id INTEGER REFERENCES commit_parent(id) DEFERRABLE INITIALLY DEFERRED);CREATE TEMP TRIGGER cleanup_commit_failure AFTER INSERT ON events WHEN NEW.type='batch_cleanup_committed' BEGIN INSERT INTO commit_child VALUES(999); END;").unwrap();
            }
            let result = f
                .store
                .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |p| {
                    if failure == "recycle" {
                        return Err(std::io::Error::other("synthetic recycle refusal").into());
                    }
                    recycle_to(p, f.trash.path())
                });
            assert!(result.is_err(), "{failure}");
            assert_eq!(
                serde_json::to_string(&before).unwrap(),
                serde_json::to_string(&f.store.batch_detail(&f.id).unwrap()).unwrap()
            );
            assert_eq!(fs::read(pack.join("context.md")).unwrap(), raw);
            assert!(
                f.app
                    .path()
                    .join(before.items[0].item.html_path.as_ref().unwrap())
                    .exists()
            );
            assert_eq!(
                f.store
                    .cleanup_state(f.app.path(), &f.id)
                    .unwrap()
                    .reports
                    .len(),
                0
            );
            assert!(f.original.exists());
        }
    }
    #[test]
    fn interrupted_finalization_survives_restart_and_preserves_changed_files() {
        let mut f = fixture();
        let before = f.store.batch_detail(&f.id).unwrap();
        let changed = f
            .app
            .path()
            .join(before.items[0].item.html_path.as_ref().unwrap());
        let s = CleanupSelection {
            clean_refs: vec!["I01".into(), "I03".into()],
            manual_refs: vec!["I03".into()],
            return_refs: vec!["I02".into(), "I04".into()],
        };
        let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
        let out = f
            .store
            .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |p| {
                recycle_to(p, f.trash.path())?;
                fs::write(&changed, "Changed by user during cleanup")?;
                Ok(())
            })
            .unwrap();
        assert_eq!(out.pending_jobs, 1);
        assert_ne!(out.detail.batch.state, "closed");
        assert_eq!(
            fs::read_to_string(&changed).unwrap(),
            "Changed by user during cleanup"
        );
        let db = f.app.path().join("test.db");
        drop(f.store);
        let mut store = Store::open(&db).unwrap();
        assert_eq!(
            store
                .finish_cleanup_jobs(f.app.path(), Some(&f.id))
                .unwrap(),
            0
        );
        assert!(changed.exists());
        fs::remove_file(&changed).unwrap();
        assert_eq!(
            store
                .finish_cleanup_jobs(f.app.path(), Some(&f.id))
                .unwrap(),
            1
        );
        assert_eq!(store.batch(&f.id).unwrap().state, "closed");
        assert_eq!(
            store
                .cleanup_state(f.app.path(), &f.id)
                .unwrap()
                .pending_jobs,
            0
        );
        assert!(
            store.cleanup_state(f.app.path(), &f.id).unwrap().reports[0]
                .content
                .contains("Status: complete")
        );
        assert!(f.original.exists());
    }
    #[test]
    fn orphan_recovery_copy_is_recycled_and_event_failure_does_not_recycle() {
        let mut f = fixture();
        let stage = f
            .app
            .path()
            .join("cleanup-staging")
            .join(ulid::Ulid::new().to_string());
        fs::create_dir_all(&stage).unwrap();
        fs::write(stage.join("0000"), "Original orphan content").unwrap();
        fs::write(
            stage.join("restore-map.json"),
            serde_json::json!({"format":"reservoir-cleanup-recovery","batch_id":f.id,"files":[]})
                .to_string(),
        )
        .unwrap();
        let s = selection();
        let p = f.store.preview_cleanup(f.app.path(), &f.id, &s).unwrap();
        f.store
            .apply_cleanup(f.app.path(), &f.id, &s, &p.token, |p| {
                recycle_to(p, f.trash.path())
            })
            .unwrap();
        assert!(!stage.exists());
        assert!(f.original.exists());
    }
}
