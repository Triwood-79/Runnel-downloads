//! Resolve only a result already present in a saved record or a matching preview.
use crate::{Error, Result, Store};
use std::path::{Component, Path, PathBuf};
fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        path.is_absolute() && !path.to_string_lossy().starts_with("//")
    }
}
fn directory(location: &str) -> Result<PathBuf> {
    if location.len() > 32768 || location.chars().any(char::is_control) {
        return Err(Error::InvalidReceipt);
    }
    let path = Path::new(location);
    if !local(path) || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(Error::InvalidReceipt);
    }
    for ancestor in path.ancestors() {
        let metadata = std::fs::symlink_metadata(ancestor)?;
        if metadata.file_type().is_symlink() {
            return Err(Error::InvalidReceipt);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(Error::InvalidReceipt);
            }
        }
    }
    let path = path.canonicalize()?;
    if !local(&path) {
        return Err(Error::InvalidReceipt);
    }
    let metadata = path.metadata()?;
    if metadata.is_dir() {
        Ok(path)
    } else if metadata.is_file() {
        path.parent()
            .map(Path::to_path_buf)
            .ok_or(Error::InvalidReceipt)
    } else {
        Err(Error::InvalidReceipt)
    }
}
impl Store {
    pub fn result_folder(
        &self,
        id: &str,
        reference: &str,
        index: usize,
        input: Option<&str>,
        token: Option<&str>,
    ) -> Result<PathBuf> {
        let detail = self.batch_detail(id)?;
        let entry = detail
            .items
            .iter()
            .find(|row| row.reference == reference)
            .ok_or(Error::InvalidReceipt)?;
        let outputs = match (input, token) {
            (Some(input), Some(token)) => {
                let preview = self.preview_receipt(id, input)?;
                if preview.token != token {
                    return Err(Error::StaleReceipt);
                }
                preview
                    .rows
                    .into_iter()
                    .find(|row| row.reference == reference)
                    .ok_or(Error::InvalidReceipt)?
                    .outputs
            }
            (None, None) => entry.outputs.clone(),
            _ => return Err(Error::InvalidReceipt),
        };
        directory(outputs.get(index).ok_or(Error::InvalidReceipt)?)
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
    fn fixture() -> (tempfile::TempDir, Store, String) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("fixture.db")).unwrap();
        let item = store
            .add_capture(
                folder.path(),
                Capture {
                    kind: Kind::Text,
                    text: "Synthetic material".into(),
                    html: None,
                    png: None,
                    file: None,
                    note: String::new(),
                    topic: String::new(),
                    source: Source::default(),
                    related_item_id: None,
                },
            )
            .unwrap();
        let batch = store
            .seal_batch(
                folder.path(),
                &SealRequest {
                    items: vec![SelectedItem {
                        id: item.id,
                        expected_updated_at: item.updated_at,
                    }],
                    title: "Result test".into(),
                    instruction: "Summarize".into(),
                    template_id: None,
                    language: "en".into(),
                    purpose: String::new(),
                },
            )
            .unwrap();
        store.mark_handed_off(&batch.batch.id, "manual").unwrap();
        (folder, store, batch.batch.id)
    }
    #[test]
    fn preview_and_saved_locations_require_matching_record_and_token() {
        let (folder, mut store, id) = fixture();
        let output = folder.path().join("result.md");
        std::fs::write(&output, "Synthetic result").unwrap();
        let input=serde_json::json!({"format":"context-receipt","version":"0.1","batch_id":id,"items":[{"ref":"I01","status":"done","summary":"Saved","outputs":[output]}]}).to_string();
        let before = serde_json::to_value(store.batch_detail(&id).unwrap()).unwrap();
        let preview = store.preview_receipt(&id, &input).unwrap();
        assert_eq!(
            store
                .result_folder(&id, "I01", 0, Some(&input), Some(&preview.token))
                .unwrap(),
            folder.path().canonicalize().unwrap()
        );
        assert!(store
            .result_folder(&id, "I01", 0, Some(&input), Some("stale"))
            .is_err());
        assert!(store
            .result_folder(&id, "I99", 0, Some(&input), Some(&preview.token))
            .is_err());
        assert!(store
            .result_folder(&id, "I01", 1, Some(&input), Some(&preview.token))
            .is_err());
        assert!(store.result_folder(&id, "I01", 0, None, None).is_err());
        assert!(store
            .result_folder(&id, "I01", 0, Some(&input), None)
            .is_err());
        assert_eq!(
            serde_json::to_value(store.batch_detail(&id).unwrap()).unwrap(),
            before
        );
        store
            .apply_receipt(&id, &input, &preview.token, false)
            .unwrap();
        assert_eq!(
            store.result_folder(&id, "I01", 0, None, None).unwrap(),
            folder.path().canonicalize().unwrap()
        );
        assert!(store
            .result_folder(&id, "I01", 0, Some(&input), Some(&preview.token))
            .is_err());
        std::fs::remove_file(&output).unwrap();
        assert!(store.result_folder(&id, "I01", 0, None, None).is_err());
    }
    #[test]
    fn folder_resolution_rejects_external_relative_missing_and_redirection() {
        let folder = tempfile::tempdir().unwrap();
        for value in [
            "https://example.invalid/result.md",
            "sandbox:/mnt/data/result.md",
            "relative.md",
            "\\\\server\\share\\result.md",
            "result\n.md",
        ] {
            assert!(directory(value).is_err(), "{value}");
        }
        assert!(directory(&folder.path().join("missing.md").to_string_lossy()).is_err());
        assert_eq!(
            directory(&folder.path().to_string_lossy()).unwrap(),
            folder.path().canonicalize().unwrap()
        );
        let nested = folder.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        assert!(directory(&nested.join("..").to_string_lossy()).is_err());
        #[cfg(windows)]
        {
            let link = folder.path().join("junction");
            let status = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(&link)
                .arg(&nested)
                .output()
                .unwrap();
            assert!(status.status.success());
            assert!(directory(&link.to_string_lossy()).is_err());
        }
        #[cfg(unix)]
        {
            let link = folder.path().join("link");
            std::os::unix::fs::symlink(&nested, &link).unwrap();
            assert!(directory(&link.to_string_lossy()).is_err());
        }
    }
}
