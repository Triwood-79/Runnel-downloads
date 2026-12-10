use crate::{Error, Result, Store, capture::Kind};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Source {
    pub app: String,
    pub window: String,
    pub title: String,
    pub url: String,
    pub file: String,
    pub page: String,
    pub section: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_context: Option<serde_json::Value>,
    pub id: String,
    pub kind: Kind,
    pub content_text: String,
    pub content_md: String,
    pub html_path: Option<String>,
    pub image_path: Option<String>,
    pub image_source_url: Option<String>,
    pub file_path: Option<String>,
    #[serde(default)]
    pub file_meta: Option<serde_json::Value>,
    pub note: String,
    pub topic: String,
    pub source: Source,
    pub related_item_id: Option<String>,
    pub enrich_state: String,
    pub captured_at: String,
    pub updated_at: String,
    pub content_edited: bool,
}
#[derive(Clone)]
pub struct Capture {
    pub kind: Kind,
    pub text: String,
    pub html: Option<String>,
    pub png: Option<Vec<u8>>,
    pub file: Option<std::path::PathBuf>,
    pub note: String,
    pub topic: String,
    pub source: Source,
    pub related_item_id: Option<String>,
}
// Tracks only files successfully created by this attempt. On ordinary failure,
// remove those files after their handles close; committed assets stay intact.
// Abrupt process termination still needs a separate recovery strategy.
#[derive(Default)]
struct CaptureAssets {
    created: Vec<PathBuf>,
    committed: bool,
}
impl Drop for CaptureAssets {
    fn drop(&mut self) {
        if !self.committed {
            for path in &self.created {
                let _ = fs::remove_file(path);
            }
        }
    }
}

impl Store {
    pub fn add_capture(&mut self, root: &Path, capture: Capture) -> Result<Item> {
        self.add_capture_with_topic(root, capture, false)
    }

    pub fn add_capture_with_topic(
        &mut self,
        root: &Path,
        capture: Capture,
        make_topic_current: bool,
    ) -> Result<Item> {
        if (capture.kind == Kind::Text && capture.text.trim().is_empty() && capture.html.is_none())
            || (capture.kind == Kind::Note && capture.text.trim().is_empty())
            || (capture.kind == Kind::Image && capture.png.is_none())
            || (capture.kind == Kind::File && capture.file.is_none())
            || capture.topic.chars().count() > 120
            || capture.text.len() > 16 * 1024 * 1024
            || capture.note.len() > 1024 * 1024
        {
            return Err(Error::InvalidCapture);
        }
        if let Some(path) = &capture.file {
            #[cfg(windows)]
            {
                use std::path::{Component, Prefix};
                if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
                {
                    return Err(Error::InvalidCapture);
                }
            }
            if !path.is_absolute() {
                return Err(Error::InvalidCapture);
            }
        }
        let id = ulid::Ulid::new().to_string();
        let now = chrono::Local::now().to_rfc3339();
        fs::create_dir_all(root.join("assets"))?;
        let mut assets = CaptureAssets::default();
        let mut html_path = None;
        let mut image_path = None;
        // Unique create_new files cannot overwrite an existing item or user file.
        for (extension, bytes) in [
            ("html", capture.html.as_ref().map(|s| s.as_bytes())),
            ("png", capture.png.as_deref()),
        ] {
            if let Some(bytes) = bytes {
                let relative = format!("assets/{id}.{extension}");
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(root.join(&relative))?;
                assets.created.push(root.join(&relative));
                file.write_all(bytes)?;
                file.sync_all()?;
                if extension == "html" {
                    html_path = Some(relative);
                } else {
                    image_path = Some(relative);
                }
            }
        }
        let file_path = capture
            .file
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let file_meta = if let Some(path) = &capture.file {
            let m = fs::metadata(path)?;
            if !m.is_file() {
                return Err(Error::InvalidCapture);
            }
            Some(serde_json::json!({"size":m.len(),"mtime":m.modified().ok().map(chrono::DateTime::<chrono::Utc>::from).map(|t|t.to_rfc3339())}).to_string())
        } else {
            None
        };
        let kind = serde_json::to_value(capture.kind)?
            .as_str()
            .unwrap_or("text")
            .to_owned();
        let enrich_state = if ["winword.exe", "wps.exe"]
            .contains(&capture.source.app.to_ascii_lowercase().as_str())
        {
            "pending"
        } else {
            "none"
        };
        let source_title = crate::capture::clean_title(&capture.source.title, &capture.source.app);
        let source_window =
            crate::capture::clean_title(&capture.source.window, &capture.source.app);
        let next_settings = if make_topic_current {
            self.capture_topic_settings(&capture.topic)?
        } else {
            None
        };
        let tx = self.connection.transaction()?;
        if let Some(settings) = next_settings {
            Self::write_settings(&tx, &settings)?;
        }
        if let Some(related) = &capture.related_item_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM items WHERE id=?1)",
                [related],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(Error::InvalidCapture);
            }
        }
        tx.execute("INSERT INTO items(id,kind,status,content_text,content_md,html_path,image_path,file_path,file_meta,note,source_app,source_window,source_title,source_url,source_file,loc_page,loc_section,topic,related_item_id,enrich_state,captured_at,updated_at) VALUES(?1,?2,'inbox',?3,'',?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?19)",
            params![id,kind,capture.text,html_path,image_path,file_path,file_meta,capture.note,capture.source.app,source_window,source_title,capture.source.url,capture.source.file,capture.source.page,capture.source.section,capture.topic,capture.related_item_id,enrich_state,now])?;
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'captured',?2)",
            params![now, serde_json::json!({"id":id,"kind":kind}).to_string()],
        )?;
        let item = Self::read_item(&tx, &id)?.ok_or(Error::InvalidCapture)?;
        tx.commit()?;
        assets.committed = true;
        Ok(item)
    }

    fn capture_topic_settings(&self, topic: &str) -> Result<Option<crate::Settings>> {
        if topic.is_empty() {
            return Ok(None);
        }
        let mut settings = self.settings()?;
        settings.current_topic = topic.to_owned();
        Ok(Some(settings))
    }

    pub fn item(&self, id: &str) -> Result<Option<Item>> {
        Self::read_item(&self.connection, id)
    }

    fn read_item(connection: &rusqlite::Connection, id: &str) -> Result<Option<Item>> {
        Ok(connection.query_row("SELECT id,kind,COALESCE(content_text,''),COALESCE(content_md,''),html_path,image_path,file_path,COALESCE(note,''),COALESCE(topic,''),COALESCE(source_app,''),COALESCE(source_window,''),COALESCE(source_title,''),COALESCE(source_url,''),COALESCE(source_file,''),COALESCE(loc_page,''),COALESCE(loc_section,''),related_item_id,enrich_state,captured_at,loc_extra,updated_at,content_edited,file_meta,return_context FROM items WHERE id=?1",[id],|r|{
            let kind:String=r.get(1)?;
            Ok(Item{return_context:r.get::<_,Option<String>>(23)?.and_then(|v|serde_json::from_str(&v).ok()),id:r.get(0)?,kind:match kind.as_str(){"image"=>Kind::Image,"file"=>Kind::File,"note"=>Kind::Note,_=>Kind::Text},content_text:r.get(2)?,content_md:r.get(3)?,html_path:r.get(4)?,image_path:r.get(5)?,image_source_url:r.get::<_,Option<String>>(19)?.and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v|v.get("imageSourceUrl").and_then(|s|s.as_str()).map(str::to_owned)),file_path:r.get(6)?,file_meta:r.get::<_,Option<String>>(22)?.and_then(|v|serde_json::from_str(&v).ok()),note:r.get(7)?,topic:r.get(8)?,source:Source{app:r.get(9)?,window:r.get(10)?,title:r.get(11)?,url:r.get(12)?,file:r.get(13)?,page:r.get(14)?,section:r.get(15)?},related_item_id:r.get(16)?,enrich_state:r.get(17)?,captured_at:r.get(18)?,updated_at:r.get(20)?,content_edited:r.get(21)?})
        }).optional()?)
    }
    pub fn inbox_items(&self) -> Result<Vec<Item>> {
        let mut query = self.connection.prepare(
            "SELECT id FROM items WHERE status='inbox' AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id) ORDER BY captured_at DESC,id DESC LIMIT 500",
        )?;
        let ids = query
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ids.iter()
            .filter_map(|id| self.item(id).transpose())
            .collect()
    }
    pub fn update_note(&mut self, id: &str, note: &str, page: &str, section: &str) -> Result<()> {
        if note.len() > 1024 * 1024 || page.chars().count() > 80 || section.chars().count() > 1000 {
            return Err(Error::InvalidCapture);
        }
        let count=self.connection.execute("UPDATE items SET note=?2,loc_page=?3,loc_section=?4,updated_at=?5 WHERE id=?1 AND status='inbox'",params![id,note,page,section,chrono::Local::now().to_rfc3339()])?;
        if count != 1 {
            return Err(Error::InvalidCapture);
        }
        Ok(())
    }
    pub fn set_markdown(&mut self, id: &str, md: &str, image_source: Option<&str>) -> Result<()> {
        if image_source.is_some_and(|s| {
            s.len() > 8192 || (!s.starts_with("http://") && !s.starts_with("https://"))
        }) {
            return Err(Error::InvalidCapture);
        }
        let extra = image_source.map(|s| serde_json::json!({"imageSourceUrl":s}).to_string());
        if md.len() > 32 * 1024 * 1024 {
            return Err(Error::InvalidCapture);
        }
        self.connection.execute(
            "UPDATE items SET content_md=?2,loc_extra=COALESCE(?3,loc_extra) WHERE id=?1 AND status='inbox' AND content_edited=0",
            params![id, md, extra],
        )?;
        Ok(())
    }
    pub fn pending_html(&self) -> Result<Vec<Item>> {
        Ok(self
            .inbox_items()?
            .into_iter()
            .filter(|i| i.html_path.is_some() && i.content_md.is_empty() && !i.content_edited)
            .collect())
    }
    pub fn enrich_source(&mut self, id: &str, source: Option<&Source>) -> Result<()> {
        if let Some(s) = source {
            self.connection.execute("UPDATE items SET source_file=?2,loc_page=CASE WHEN COALESCE(loc_page,'')='' THEN ?3 ELSE loc_page END,loc_section=CASE WHEN COALESCE(loc_section,'')='' THEN ?4 ELSE loc_section END,enrich_state='done',updated_at=?5 WHERE id=?1 AND status='inbox'",params![id,s.file,s.page,s.section,chrono::Local::now().to_rfc3339()])?;
        } else {
            self.connection.execute(
                "UPDATE items SET enrich_state='failed' WHERE id=?1 AND enrich_state='pending' AND status='inbox'",
                [id],
            )?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(kind: Kind) -> Capture {
        Capture {
            kind,
            text: "Original 中文".into(),
            html: None,
            png: None,
            file: None,
            note: "My note".into(),
            topic: "Trip".into(),
            source: Source::default(),
            related_item_id: None,
        }
    }
    #[test]
    fn capture_topics_follow_successful_choices_and_keep_previous_names() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("capture.db")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.current_topic = "Home topic".into();
        store.save_settings(&settings).unwrap();

        let mut note = fixture(Kind::Note);
        note.topic = "New topic".into();
        note.related_item_id = Some("missing".into());
        assert!(store.add_capture_with_topic(folder.path(), note.clone(), true).is_err());
        assert_eq!(store.settings().unwrap().current_topic, "Home topic");
        assert_eq!(store.capture_topics().unwrap(), ["Home topic"]);

        note.related_item_id = None;
        let saved = store.add_capture_with_topic(folder.path(), note, true).unwrap();
        assert_eq!(saved.topic, "New topic");
        assert_eq!(store.settings().unwrap().current_topic, "New topic");

        store.update_annotation_with_topic(&saved.id, "edited", "", "", None, Some("")).unwrap();
        assert_eq!(store.item(&saved.id).unwrap().unwrap().topic, "");
        assert_eq!(store.settings().unwrap().current_topic, "New topic");
        assert_eq!(store.capture_topics().unwrap(), ["Home topic", "New topic"]);
    }

    #[test]
    fn rejected_capture_removes_only_its_new_assets() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = Store::open(&folder.path().join("capture.db")).unwrap();
        fs::create_dir_all(folder.path().join("assets")).unwrap();
        let existing = folder.path().join("assets/existing.png");
        fs::write(&existing, b"existing asset").unwrap();
        let mut capture = fixture(Kind::Text);
        capture.html = Some("<p>synthetic</p>".into());
        capture.png = Some(vec![1, 2, 3]);
        capture.related_item_id = Some("missing-related-item".into());
        assert!(s.add_capture(folder.path(), capture).is_err());
        assert!(s.inbox_items().unwrap().is_empty());
        assert_eq!(fs::read(&existing).unwrap(), b"existing asset");
        assert_eq!(
            fs::read_dir(folder.path().join("assets")).unwrap().count(),
            1
        );
    }
    #[test]
    fn failed_event_insert_rolls_back_item_and_new_assets() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = Store::open(&folder.path().join("capture.db")).unwrap();
        s.connection.execute_batch("CREATE TEMP TRIGGER reject_capture_event BEFORE INSERT ON events WHEN NEW.type='captured' BEGIN SELECT RAISE(ABORT,'synthetic write failure'); END;").unwrap();
        let mut capture = fixture(Kind::Image);
        capture.png = Some(vec![1, 2, 3]);
        assert!(s.add_capture(folder.path(), capture).is_err());
        assert!(s.inbox_items().unwrap().is_empty());
        assert_eq!(
            fs::read_dir(folder.path().join("assets")).unwrap().count(),
            0
        );
        s.connection
            .execute_batch("DROP TRIGGER reject_capture_event")
            .unwrap();
        let mut retry = fixture(Kind::Image);
        retry.png = Some(vec![4, 5, 6]);
        let saved = s.add_capture(folder.path(), retry).unwrap();
        drop(s);
        let s = Store::open(&folder.path().join("capture.db")).unwrap();
        assert_eq!(s.inbox_items().unwrap().len(), 1);
        assert_eq!(
            fs::read(
                folder
                    .path()
                    .join(s.item(&saved.id).unwrap().unwrap().image_path.unwrap())
            )
            .unwrap(),
            vec![4, 5, 6]
        );
    }
    #[test]
    fn invalid_file_metadata_does_not_leave_html_asset() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = Store::open(&folder.path().join("capture.db")).unwrap();
        let mut capture = fixture(Kind::File);
        capture.file = Some(folder.path().join("missing-fixture.txt"));
        capture.html = Some("<p>synthetic</p>".into());
        assert!(s.add_capture(folder.path(), capture).is_err());
        assert!(s.inbox_items().unwrap().is_empty());
        assert_eq!(
            fs::read_dir(folder.path().join("assets")).unwrap().count(),
            0
        );
    }
    #[test]
    fn original_and_note_stay_separate_across_restart() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("capture.db");
        let mut s = Store::open(&db).unwrap();
        let item = s.add_capture(folder.path(), fixture(Kind::Text)).unwrap();
        s.set_markdown(
            &item.id,
            "Original 中文",
            Some("https://fixture.invalid/original.png"),
        )
        .unwrap();
        drop(s);
        let s = Store::open(&db).unwrap();
        let got = s.item(&item.id).unwrap().unwrap();
        assert_eq!(got.content_text, "Original 中文");
        assert_eq!(
            got.image_source_url.as_deref(),
            Some("https://fixture.invalid/original.png")
        );
        assert_eq!(got.note, "My note");
        assert_eq!(s.inbox_items().unwrap().len(), 1);
    }
    #[test]
    fn references_do_not_copy_or_change_user_files() {
        let folder = tempfile::tempdir().unwrap();
        let original = folder.path().join("original.txt");
        fs::write(&original, "unchanged").unwrap();
        let mut s = Store::open(&folder.path().join("capture.db")).unwrap();
        let mut c = fixture(Kind::File);
        c.file = Some(original.clone());
        s.add_capture(folder.path(), c).unwrap();
        assert_eq!(fs::read_to_string(original).unwrap(), "unchanged");
        assert_eq!(
            fs::read_dir(folder.path().join("assets")).unwrap().count(),
            0
        );
    }
    #[test]
    fn blank_note_is_not_created_and_batched_content_cannot_change() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = Store::open(&folder.path().join("capture.db")).unwrap();
        let mut empty = fixture(Kind::Note);
        empty.text.clear();
        assert!(s.add_capture(folder.path(), empty).is_err());
        let item = s.add_capture(folder.path(), fixture(Kind::Text)).unwrap();
        s.connection
            .execute("UPDATE items SET status='batched' WHERE id=?1", [&item.id])
            .unwrap();
        assert!(s.update_note(&item.id, "overwrite", "", "").is_err());
        assert_eq!(s.item(&item.id).unwrap().unwrap().note, "My note");
    }
}

impl Store {
    pub fn is_inbox(&self, id: &str) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM items WHERE id=?1 AND status='inbox' AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id))",
            [id],
            |r| r.get(0),
        )?)
    }
}

impl Store {
    pub fn update_source_fields(&mut self, id: &str, source: &Source) -> Result<()> {
        if source.title.chars().count() > 2000
            || source.url.len() > 8192
            || source.file.len() > 32768
            || (!source.url.is_empty()
                && !source.url.starts_with("https://")
                && !source.url.starts_with("http://"))
        {
            return Err(Error::InvalidCapture);
        }
        let original = self.item(id)?.ok_or(Error::InvalidCapture)?;
        let title = crate::capture::clean_title(&source.title, &original.source.app);
        let window = crate::capture::clean_title(&original.source.window, &original.source.app);
        let count=self.connection.execute("UPDATE items SET source_title=?2,source_url=?3,source_file=?4,updated_at=?5,source_window=?6 WHERE id=?1 AND status='inbox'",params![id,title,source.url,source.file,chrono::Local::now().to_rfc3339(),window])?;
        if count != 1 {
            return Err(Error::InvalidCapture);
        }
        Ok(())
    }
}

impl Store {
    pub fn update_annotation(
        &mut self,
        id: &str,
        note: &str,
        page: &str,
        section: &str,
        source: Option<&Source>,
    ) -> Result<()> {
        self.update_annotation_with_topic(id, note, page, section, source, None)
    }

    pub fn update_annotation_with_topic(
        &mut self,
        id: &str,
        note: &str,
        page: &str,
        section: &str,
        source: Option<&Source>,
        topic: Option<&str>,
    ) -> Result<()> {
        if topic.is_some_and(|name| name.chars().count() > 120) {
            return Err(Error::InvalidCapture);
        }
        if note.len() > 1024 * 1024 || page.chars().count() > 80 || section.chars().count() > 1000 {
            return Err(Error::InvalidCapture);
        }
        if let Some(s) = source {
            if s.title.chars().count() > 2000
                || s.url.len() > 8192
                || s.file.len() > 32768
                || (!s.url.is_empty()
                    && !s.url.starts_with("https://")
                    && !s.url.starts_with("http://"))
            {
                return Err(Error::InvalidCapture);
            }
        }
        // The stored process identity is authoritative; callers cannot bypass browser cleanup.
        let normalized = if let Some(s) = source {
            let original = self.item(id)?.ok_or(Error::InvalidCapture)?;
            Some((
                crate::capture::clean_title(&s.title, &original.source.app),
                crate::capture::clean_title(&original.source.window, &original.source.app),
            ))
        } else {
            None
        };
        let next_settings = topic.map(|name| self.capture_topic_settings(name)).transpose()?.flatten();
        let tx = self.connection.transaction()?;
        if let Some(settings) = next_settings {
            Self::write_settings(&tx, &settings)?;
        }
        let count=tx.execute("UPDATE items SET note=?2,loc_page=?3,loc_section=?4,source_title=COALESCE(?5,source_title),source_url=COALESCE(?6,source_url),source_file=COALESCE(?7,source_file),updated_at=?8,source_window=COALESCE(?9,source_window),topic=COALESCE(?10,topic) WHERE id=?1 AND status='inbox'",
            params![id,note,page,section,normalized.as_ref().map(|s|s.0.as_str()),source.map(|s|s.url.as_str()),source.map(|s|s.file.as_str()),chrono::Local::now().to_rfc3339(),normalized.as_ref().map(|s|s.1.as_str()),topic])?;
        if count != 1 {
            return Err(Error::InvalidCapture);
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod annotation_tests {
    use super::*;
    #[test]
    fn browser_capture_persists_only_its_page_title_and_url() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("fixture.db");
        let mut store = Store::open(&db).unwrap();
        let item = store
            .add_capture(
                folder.path(),
                Capture {
                    kind: Kind::Text,
                    text: "Selected excerpt".into(),
                    html: None,
                    png: None,
                    file: None,
                    note: "My note".into(),
                    topic: String::new(),
                    related_item_id: None,
                    source: Source {
                        app: "msedge.exe".into(),
                        window: "来源页面 和另外 21 个页面 - Microsoft Edge".into(),
                        title: "来源页面 和另外 21 个页面".into(),
                        url: "https://example.invalid/exact-page?q=keep#section".into(),
                        ..Default::default()
                    },
                },
            )
            .unwrap();
        drop(store);
        let store = Store::open(&db).unwrap();
        let saved = store.item(&item.id).unwrap().unwrap();
        assert_eq!(saved.source.title, "来源页面");
        assert_eq!(saved.source.window, "来源页面");
        assert_eq!(
            saved.source.url,
            "https://example.invalid/exact-page?q=keep#section"
        );
        assert_eq!(saved.content_text, "Selected excerpt");
        assert_eq!(saved.note, "My note");
    }
    #[test]
    fn all_capture_kinds_and_source_updates_keep_browser_decoration_out_of_storage() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let db = root.join("source-writes.db");
        let original_file = root.join("Original and 8 more pages.txt");
        fs::write(&original_file, b"User file must not change.").unwrap();
        let mut store = Store::open(&db).unwrap();
        let body = "Original body 和另外 8 个页面 is real content.";
        let note = "My note and 8 more pages must stay literal.";
        let mut ids = Vec::new();
        for kind in [Kind::Text, Kind::Image, Kind::Note, Kind::File] {
            let item = store
                .add_capture(
                    root,
                    Capture {
                        kind,
                        text: body.into(),
                        html: None,
                        png: (kind == Kind::Image).then(|| vec![1, 2, 3]),
                        file: (kind == Kind::File).then(|| original_file.clone()),
                        note: note.into(),
                        topic: String::new(),
                        related_item_id: None,
                        source: Source {
                            app: r"C:\Browser\msedge.EXE".into(),
                            title: "Actual page 和另外 8 个页面 - Microsoft Edge - Work".into(),
                            window: "Actual page and 1 more page - Personal - Microsoft Edge"
                                .into(),
                            url: "https://example.invalid/and-8-more-pages?keep=1#note".into(),
                            ..Default::default()
                        },
                    },
                )
                .unwrap();
            assert_eq!(item.source.title, "Actual page");
            assert_eq!(item.source.window, "Actual page");
            let mut patch = item.source.clone();
            patch.app = "notes.exe".into(); // Incoming process identity is not editable.
            patch.title = "Updated page 和另外 8 个页面 - Microsoft Edge".into();
            store.update_source_fields(&item.id, &patch).unwrap();
            assert_eq!(
                store.item(&item.id).unwrap().unwrap().source.title,
                "Updated page"
            );
            patch.title = "Annotated page and 2 more tabs - Microsoft Edge".into();
            store
                .update_annotation(&item.id, note, "3", "Section", Some(&patch))
                .unwrap();
            let saved = store.item(&item.id).unwrap().unwrap();
            assert_eq!(saved.source.title, "Annotated page");
            assert_eq!(saved.source.window, "Actual page");
            assert_eq!(saved.content_text, body);
            assert_eq!(saved.note, note);
            assert_eq!(saved.source.app, item.source.app);
            assert_eq!(saved.source.url, item.source.url);
            if let Some(image) = saved.image_path {
                assert_eq!(fs::read(root.join(image)).unwrap(), vec![1, 2, 3]);
            }
            if kind == Kind::File {
                assert_eq!(saved.file_path, item.file_path);
            }
            ids.push(item.id);
        }
        drop(store);
        let store = Store::open(&db).unwrap();
        for id in ids {
            let saved = store.item(&id).unwrap().unwrap();
            assert_eq!(saved.source.title, "Annotated page");
            assert_eq!(saved.content_text, body);
            assert_eq!(saved.note, note);
        }
        assert_eq!(
            fs::read(&original_file).unwrap(),
            b"User file must not change."
        );
    }

    #[test]
    fn invalid_source_cannot_partially_save_note_and_batched_annotations_are_frozen() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = Store::open(&folder.path().join("fixture.db")).unwrap();
        let item = s
            .add_capture(
                folder.path(),
                Capture {
                    kind: Kind::Text,
                    text: "Original excerpt".into(),
                    html: None,
                    png: None,
                    file: None,
                    note: "Previous note".into(),
                    topic: String::new(),
                    source: Source::default(),
                    related_item_id: None,
                },
            )
            .unwrap();
        let mut source = Source::default();
        source.url = "javascript:bad".into();
        assert!(
            s.update_annotation(&item.id, "should not save", "3", "Section", Some(&source))
                .is_err()
        );
        assert_eq!(s.item(&item.id).unwrap().unwrap().note, "Previous note");
        source.url = "https://fixture.invalid".into();
        source.title = "Fixture".into();
        s.update_annotation(&item.id, "New note", "3", "Section", Some(&source))
            .unwrap();
        let saved = s.item(&item.id).unwrap().unwrap();
        assert_eq!(saved.source.page, "3");
        assert_eq!(saved.source.title, "Fixture");
        assert_eq!(saved.content_text, "Original excerpt");
        s.connection
            .execute("UPDATE items SET status='batched' WHERE id=?1", [&item.id])
            .unwrap();
        assert!(
            s.update_annotation(&item.id, "overwrite", "", "", None)
                .is_err()
        );
        assert!(!s.is_inbox(&item.id).unwrap());
        assert!(s.queue_inbox_deletion(&[item.id.clone()], 5000).is_err());
    }
}
