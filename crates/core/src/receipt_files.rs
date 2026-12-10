//! Bounded local receipt discovery. Content stays local and is never applied here.
use crate::{Error, Result, pack};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};
#[derive(Clone, Debug)]
pub struct ReceiptSource {
    pub batch_id: String,
    pub kind: String,
    pub directory: PathBuf,
    pub current_pack: PathBuf,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptNotice {
    pub id: String,
    pub batch_id: String,
    pub kind: String,
    pub directory: String,
    pub fingerprint: String,
}
fn hash(value: impl Hash) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    format!("{:016x}", h.finish())
}
impl ReceiptSource {
    pub fn id(&self) -> String {
        hash((&self.batch_id, &self.kind, self.directory.to_string_lossy()))
    }
}
fn local(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        !path.to_string_lossy().starts_with("//")
    }
}
fn strict_directory(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let canonical = absolute.canonicalize()?;
    #[cfg(windows)]
    fn comparable(p: &Path) -> String {
        p.to_string_lossy()
            .strip_prefix("\\\\?\\")
            .unwrap_or(&p.to_string_lossy())
            .trim_end_matches('\\')
            .to_lowercase()
    }
    #[cfg(not(windows))]
    fn comparable(p: &Path) -> String {
        p.to_string_lossy().trim_end_matches('/').into()
    }
    if comparable(&absolute) != comparable(&canonical) || !canonical.is_dir() {
        return Err(Error::InvalidReceipt);
    }
    Ok(canonical)
}
fn canonical_file(dir: &Path, name: &str) -> Result<PathBuf> {
    let expected = dir.join(name);
    let actual = expected.canonicalize()?;
    if actual != expected {
        return Err(Error::InvalidReceipt);
    }
    Ok(actual)
}
/// Returns None when this pass's byte budget is exhausted; unsafe/missing files fail closed.
pub fn read(source: &ReceiptSource, budget: &mut u64) -> Result<Option<(String, String)>> {
    if !local(&source.directory) || !local(&source.current_pack) {
        return Err(Error::InvalidReceipt);
    }
    let dir = strict_directory(&source.directory)?;
    let current = strict_directory(&source.current_pack)?;
    let path = canonical_file(&dir, "receipt.json")?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
        return Err(Error::InvalidReceipt);
    }
    let mut manifests = Vec::new();
    for parent in [&current, &dir] {
        let p = canonical_file(parent, "manifest.json")?;
        let size = std::fs::metadata(&p)?.len();
        if size > 2 * 1024 * 1024 {
            return Err(Error::InvalidReceipt);
        }
        manifests.push((p, size));
    }
    let needed = meta.len() + manifests.iter().map(|(_, n)| n).sum::<u64>();
    if needed > *budget {
        return Ok(None);
    }
    *budget -= needed;
    let expected = pack::read_bounded(&manifests[0].0, 2 * 1024 * 1024)?;
    let found = pack::read_bounded(&manifests[1].0, 2 * 1024 * 1024)?;
    if expected != found {
        return Err(Error::InvalidReceipt);
    }
    let manifest: serde_json::Value = serde_json::from_slice(&expected)?;
    if manifest["batch_id"].as_str() != Some(source.batch_id.as_str())
        || manifest["format"] != "context-pack"
    {
        return Err(Error::InvalidReceipt);
    }
    let bytes = pack::read_bounded(&path, 2 * 1024 * 1024)?;
    let text = String::from_utf8(bytes).map_err(|_| Error::InvalidReceipt)?;
    let after = std::fs::metadata(&path)?;
    if text.trim().is_empty()
        || meta.len() != after.len()
        || meta.modified().ok() != after.modified().ok()
        || canonical_file(&dir, "receipt.json")? != path
        || strict_directory(&source.directory)? != dir
    {
        return Err(Error::InvalidReceipt);
    }
    let fingerprint = hash((&text, expected));
    Ok(Some((text, fingerprint)))
}
#[derive(Default)]
pub struct ReceiptMonitor {
    observed: HashMap<String, (String, bool)>,
    acknowledged: HashMap<String, String>,
    notices: Vec<ReceiptNotice>,
    cursor: usize,
}
impl ReceiptMonitor {
    pub fn notices(&self) -> Vec<ReceiptNotice> {
        self.notices.clone()
    }
    pub fn acknowledge(&mut self, id: &str, fingerprint: &str) -> bool {
        if !self
            .notices
            .iter()
            .any(|n| n.id == id && n.fingerprint == fingerprint)
        {
            return false;
        }
        self.acknowledged.insert(id.into(), fingerprint.into());
        self.notices.retain(|n| n.id != id);
        true
    }
    pub fn scan(&mut self, sources: &[ReceiptSource]) -> bool {
        let before = self.notices.clone();
        let ids = sources
            .iter()
            .map(ReceiptSource::id)
            .collect::<HashSet<_>>();
        self.notices.retain(|n| ids.contains(&n.id));
        self.observed.retain(|id, _| ids.contains(id));
        self.acknowledged.retain(|id, _| ids.contains(id));
        if sources.is_empty() {
            self.cursor = 0;
            return self.notices != before;
        }
        let mut budget = 16 * 1024 * 1024;
        for _ in 0..sources.len().min(32) {
            self.cursor %= sources.len();
            let source = &sources[self.cursor];
            self.cursor += 1;
            let id = source.id();
            match read(source, &mut budget) {
                Ok(None) => continue,
                Ok(Some((_, fingerprint))) => {
                    let stable = self
                        .observed
                        .get(&id)
                        .is_some_and(|(old, _)| old == &fingerprint);
                    self.observed
                        .insert(id.clone(), (fingerprint.clone(), stable));
                    self.notices.retain(|n| n.id != id);
                    if stable && self.acknowledged.get(&id) != Some(&fingerprint) {
                        self.notices.push(ReceiptNotice {
                            id,
                            batch_id: source.batch_id.clone(),
                            kind: source.kind.clone(),
                            directory: source.directory.to_string_lossy().into(),
                            fingerprint,
                        });
                    }
                }
                Err(_) => {
                    self.observed.remove(&id);
                    self.notices.retain(|n| n.id != id);
                }
            }
        }
        self.notices.sort_by(|a, b| a.id.cmp(&b.id));
        self.notices != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(root: &Path, name: &str, kind: &str, current: &Path) -> ReceiptSource {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"format":"context-pack","batch_id":"B-test","instruction":"current"}"#,
        )
        .unwrap();
        ReceiptSource {
            batch_id: "B-test".into(),
            kind: kind.into(),
            directory: dir,
            current_pack: current.into(),
        }
    }
    #[test]
    fn stable_sources_ack_change_remove_and_close_are_read_only() {
        let root = tempfile::tempdir().unwrap();
        let pack = root.path().join("pack");
        let a = source(root.path(), "pack", "pack", &pack);
        let b = source(root.path(), "export", "export", &pack);
        for s in [&a, &b] {
            std::fs::write(s.directory.join("receipt.json"), "result one").unwrap();
        }
        let mut m = ReceiptMonitor::default();
        assert!(!m.scan(&[a.clone(), b.clone()]));
        assert!(m.scan(&[a.clone(), b.clone()]));
        assert_eq!(m.notices().len(), 2);
        let n = m.notices()[0].clone();
        assert!(m.acknowledge(&n.id, &n.fingerprint));
        assert!(!m.acknowledge(&n.id, "old"));
        m.scan(&[a.clone(), b.clone()]);
        assert_eq!(m.notices().len(), 1);
        let changed = if a.id() == n.id { &a } else { &b };
        std::fs::write(changed.directory.join("receipt.json"), "result two").unwrap();
        m.scan(&[a.clone(), b.clone()]);
        m.scan(&[a.clone(), b.clone()]);
        assert_eq!(m.notices().len(), 2);
        std::fs::remove_file(a.directory.join("receipt.json")).unwrap();
        m.scan(&[a.clone(), b.clone()]);
        assert_eq!(m.notices().len(), 1);
        assert!(m.scan(&[]));
        assert!(m.notices().is_empty());
        assert_eq!(
            std::fs::read_to_string(b.directory.join("receipt.json")).unwrap(),
            if b.id() == n.id {
                "result two"
            } else {
                "result one"
            }
        );
    }
    #[test]
    fn unsafe_obsolete_invalid_empty_and_budget_cases_fail_closed() {
        let root = tempfile::tempdir().unwrap();
        let pack = root.path().join("pack");
        let a = source(root.path(), "pack", "pack", &pack);
        let b = source(root.path(), "export", "export", &pack);
        std::fs::write(a.directory.join("receipt.json"), "valid").unwrap();
        std::fs::write(b.directory.join("receipt.json"), "valid").unwrap();
        assert!(read(&a, &mut 0).unwrap().is_none());
        assert_eq!(read(&a, &mut 1_000_000).unwrap().unwrap().0, "valid");
        std::fs::write(
            b.directory.join("manifest.json"),
            r#"{"format":"context-pack","batch_id":"B-test","instruction":"obsolete"}"#,
        )
        .unwrap();
        assert!(read(&b, &mut 1_000_000).is_err());
        for bytes in [vec![255, 254, 255], b"   ".to_vec()] {
            std::fs::write(a.directory.join("receipt.json"), bytes).unwrap();
            assert!(read(&a, &mut 1_000_000).is_err());
        }
        std::fs::File::create(a.directory.join("receipt.json"))
            .unwrap()
            .set_len(2 * 1024 * 1024 + 1)
            .unwrap();
        assert!(read(&a, &mut 10_000_000).is_err());
        let mut relative = a.clone();
        relative.directory = "relative".into();
        assert!(read(&relative, &mut 1_000_000).is_err());
        let mut unc = a.clone();
        unc.directory = PathBuf::from("//server/share");
        assert!(read(&unc, &mut 1_000_000).is_err());
        std::fs::write(a.directory.join("receipt.json"), "valid").unwrap();
        std::fs::write(
            a.directory.join("manifest.json"),
            r#"{"format":"context-pack","batch_id":"wrong"}"#,
        )
        .unwrap();
        assert!(read(&a, &mut 1_000_000).is_err());
    }
    #[test]
    fn round_robin_reaches_sources_beyond_first_pass() {
        let root = tempfile::tempdir().unwrap();
        let mut sources = Vec::new();
        for n in 0..40 {
            let dir = root.path().join(format!("pack{n}"));
            let s = source(root.path(), &format!("pack{n}"), "pack", &dir);
            std::fs::write(s.directory.join("receipt.json"), "ready").unwrap();
            sources.push(s);
        }
        let mut m = ReceiptMonitor::default();
        for _ in 0..4 {
            m.scan(&sources);
        }
        assert_eq!(m.notices().len(), 40);
    }
}
