pub fn valid_deletion_token(token: &str) -> bool {
    ulid::Ulid::from_string(token).is_ok()
}
use crate::{
    Error, Result, Store,
    capture::Kind,
    items::{Item, Source},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const ACTIVE: &str =
    "status='inbox' AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id)";
const FILTER: &str = r#" AND (?1='' OR COALESCE(content_text,'') LIKE ?1 ESCAPE '\' OR COALESCE(content_md,'') LIKE ?1 ESCAPE '\' OR COALESCE(note,'') LIKE ?1 ESCAPE '\' OR COALESCE(source_title,'') LIKE ?1 ESCAPE '\' OR COALESCE(source_url,'') LIKE ?1 ESCAPE '\' OR COALESCE(source_file,'') LIKE ?1 ESCAPE '\') AND (?2 IS NULL OR COALESCE(topic,'')=?2)"#;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteBatch {
    pub token: String,
    pub expires_at: i64,
    pub count: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxPage {
    pub items: Vec<Item>,
    pub total: i64,
    pub topics: Vec<String>,
    pub pending_deletes: Vec<DeleteBatch>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemEdit {
    pub id: String,
    pub expected_updated_at: String,
    #[serde(default)]
    pub edit_content: bool,
    pub content_text: String,
    pub content_md: String,
    pub note: String,
    pub topic: String,
    pub source: Source,
    pub related_item_id: Option<String>,
}
fn pattern(keyword: &str, topic: Option<&str>) -> Result<String> {
    if keyword.len() > 4000 || topic.is_some_and(|s| s.chars().count() > 120) {
        return Err(Error::InvalidCapture);
    }
    let k = keyword.trim();
    Ok(if k.is_empty() {
        String::new()
    } else {
        format!(
            "%{}%",
            k.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )
    })
}
#[derive(Serialize)]
pub struct RelatedChoice {
    pub id: String,
    pub label: String,
}
impl Store {
    pub fn query_recycle_bin(&self, keyword: &str, offset: u32, limit: u32) -> Result<InboxPage> {
        if limit == 0 || limit > 100 {
            return Err(Error::InvalidCapture);
        }
        let pattern = pattern(keyword, None)?;
        let total = self.connection.query_row(
            &format!("SELECT count(*) FROM items WHERE status='trashed'{FILTER}"),
            params![pattern, Option::<String>::None],
            |r| r.get(0),
        )?;
        let mut q = self.connection.prepare(&format!("SELECT id FROM items WHERE status='trashed'{FILTER} ORDER BY trashed_at DESC,id DESC LIMIT ?3 OFFSET ?4"))?;
        let ids = q
            .query_map(
                params![pattern, Option::<String>::None, limit, offset],
                |r| r.get::<_, String>(0),
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let items = ids
            .iter()
            .map(|id| self.item(id)?.ok_or(Error::InvalidCapture))
            .collect::<Result<Vec<_>>>()?;
        Ok(InboxPage {
            items,
            total,
            topics: Vec::new(),
            pending_deletes: Vec::new(),
        })
    }
    pub fn move_to_recycle_bin(&mut self, ids: &[String]) -> Result<()> {
        self.change_recycle_state(ids, false)
    }
    pub fn restore_from_recycle_bin(&mut self, ids: &[String]) -> Result<()> {
        self.change_recycle_state(ids, true)
    }
    fn change_recycle_state(&mut self, ids: &[String], restore: bool) -> Result<()> {
        if ids.is_empty()
            || ids.len() > 10000
            || ids.iter().collect::<HashSet<_>>().len() != ids.len()
        {
            return Err(Error::InvalidCapture);
        }
        let now = chrono::Utc::now().to_rfc3339();
        let tx = self.connection.transaction()?;
        for id in ids {
            let n = if restore {
                tx.execute("UPDATE items SET status='inbox',trashed_at=NULL,updated_at=?2 WHERE id=?1 AND status='trashed'", params![id,now])?
            } else {
                tx.execute("UPDATE items SET status='trashed',trashed_at=?2,updated_at=?2 WHERE id=?1 AND status='inbox' AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id)", params![id,now])?
            };
            if n != 1 {
                return Err(Error::InvalidCapture);
            }
        }
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,?2,?3)",
            params![
                now,
                if restore {
                    "item_restored"
                } else {
                    "item_trashed"
                },
                serde_json::json!({"ids":ids}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn related_inbox_choices(&self) -> Result<Vec<RelatedChoice>> {
        let mut q=self.connection.prepare(&format!("SELECT id,COALESCE(substr(content_text,1,60),''),COALESCE(source_title,''),COALESCE(source_app,''),kind FROM items WHERE {ACTIVE} ORDER BY captured_at DESC,id DESC LIMIT 10000"))?;
        Ok(q.query_map([], |r| {
            let text: String = r.get(1)?;
            let title: String = r.get(2)?;
            let app: String = r.get(3)?;
            let title = crate::capture::clean_title(&title, &app);
            Ok(RelatedChoice {
                id: r.get(0)?,
                label: if !text.is_empty() {
                    text
                } else if !title.is_empty() {
                    title
                } else {
                    r.get(4)?
                },
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn query_inbox(
        &self,
        keyword: &str,
        topic: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<InboxPage> {
        if limit == 0 || limit > 100 {
            return Err(Error::InvalidCapture);
        }
        let p = pattern(keyword, topic)?;
        let total = self.connection.query_row(
            &format!("SELECT count(*) FROM items WHERE {ACTIVE}{FILTER}"),
            params![p, topic],
            |r| r.get(0),
        )?;
        let mut q=self.connection.prepare(&format!("SELECT id FROM items WHERE {ACTIVE}{FILTER} ORDER BY captured_at DESC,id DESC LIMIT ?3 OFFSET ?4"))?;
        let ids = q
            .query_map(params![p, topic, limit, offset], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let items = ids
            .iter()
            .map(|id| self.item(id)?.ok_or(Error::InvalidCapture))
            .collect::<Result<Vec<_>>>()?;
        let mut q=self.connection.prepare(&format!("SELECT DISTINCT COALESCE(topic,'') FROM items WHERE {ACTIVE} ORDER BY COALESCE(topic,'') COLLATE NOCASE"))?;
        let topics = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(InboxPage {
            items,
            total,
            topics,
            pending_deletes: self.pending_deletions()?,
        })
    }
    pub fn matching_inbox_ids(&self, keyword: &str, topic: Option<&str>) -> Result<Vec<String>> {
        let p = pattern(keyword, topic)?;
        let mut q=self.connection.prepare(&format!("SELECT id FROM items WHERE {ACTIVE}{FILTER} ORDER BY captured_at DESC,id DESC LIMIT 10001"))?;
        let ids = q
            .query_map(params![p, topic], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.len() > 10000 {
            return Err(Error::InvalidCapture);
        }
        Ok(ids)
    }
    pub fn edit_inbox_item(&mut self, e: &ItemEdit) -> Result<Item> {
        if e.content_text.len() > 16 * 1024 * 1024
            || e.content_md.len() > 32 * 1024 * 1024
            || e.note.len() > 1024 * 1024
            || e.topic.chars().count() > 120
            || e.source.title.chars().count() > 2000
            || e.source.url.len() > 8192
            || e.source.file.len() > 32768
            || e.source.page.chars().count() > 80
            || e.source.section.chars().count() > 1000
        {
            return Err(Error::InvalidCapture);
        }
        if !e.source.url.is_empty() {
            url_for_edit(&e.source.url)?;
        }
        let old = self.item(&e.id)?.ok_or(Error::InvalidCapture)?;
        if old.updated_at != e.expected_updated_at || !self.is_inbox(&e.id)? {
            return Err(Error::InvalidCapture);
        }
        if e.edit_content
            && matches!(old.kind, Kind::Text | Kind::Note)
            && e.content_text.trim().is_empty()
            && e.content_md.trim().is_empty()
        {
            return Err(Error::InvalidCapture);
        }
        let tx = self.connection.transaction()?;
        if let Some(related) = &e.related_item_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM items WHERE id=?1)",
                [related],
                |r| r.get(0),
            )?;
            let cycle:bool=tx.query_row("WITH RECURSIVE chain(id) AS(SELECT ?1 UNION SELECT items.related_item_id FROM items JOIN chain ON items.id=chain.id WHERE items.related_item_id IS NOT NULL) SELECT EXISTS(SELECT 1 FROM chain WHERE id=?2)",params![related,e.id],|r|r.get(0))?;
            if !exists || cycle {
                return Err(Error::InvalidCapture);
            }
        }
        let now = chrono::Local::now().to_rfc3339();
        let content_changed = e.edit_content
            && matches!(old.kind, Kind::Text | Kind::Note)
            && (old.content_text != e.content_text || old.content_md != e.content_md);
        let text = if e.edit_content && matches!(old.kind, Kind::Text | Kind::Note) {
            &e.content_text
        } else {
            &old.content_text
        };
        let md = if e.edit_content && old.kind == Kind::Text {
            &e.content_md
        } else {
            &old.content_md
        };
        let source_title = crate::capture::clean_title(&e.source.title, &old.source.app);
        let source_window = crate::capture::clean_title(&old.source.window, &old.source.app);
        let changed=tx.execute("UPDATE items SET content_text=?2,content_md=?3,note=?4,topic=?5,source_title=?6,source_url=?7,source_file=?8,loc_page=?9,loc_section=?10,related_item_id=?11,updated_at=?12,content_edited=CASE WHEN ?13 THEN 1 ELSE content_edited END,source_window=?15 WHERE id=?1 AND status='inbox' AND updated_at=?14 AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id)",params![e.id,text,md,e.note,e.topic.trim(),source_title,e.source.url,e.source.file,e.source.page,e.source.section,e.related_item_id,now,content_changed,e.expected_updated_at,source_window])?;
        if changed != 1 {
            return Err(Error::InvalidCapture);
        }
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'item_edited',?2)",
            params![now, serde_json::json!({"id":e.id}).to_string()],
        )?;
        tx.commit()?;
        self.item(&e.id)?.ok_or(Error::InvalidCapture)
    }
    #[cfg(test)]
    pub fn queue_inbox_deletion(&mut self, ids: &[String], expires_at: i64) -> Result<DeleteBatch> {
        if ids.is_empty()
            || ids.len() > 10000
            || ids.iter().collect::<HashSet<_>>().len() != ids.len()
        {
            return Err(Error::InvalidCapture);
        }
        let token = ulid::Ulid::new().to_string();
        let tx = self.connection.transaction()?;
        for id in ids {
            let active: bool = tx.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM items WHERE id=?1 AND {ACTIVE})"),
                [id],
                |r| r.get(0),
            )?;
            if !active {
                return Err(Error::InvalidCapture);
            }
            tx.execute(
                "INSERT INTO pending_deletions(item_id,token,expires_at) VALUES(?1,?2,?3)",
                params![id, token, expires_at],
            )?;
        }
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'delete_queued',?2)",
            params![
                chrono::Local::now().to_rfc3339(),
                serde_json::json!({"token":token,"ids":ids}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(DeleteBatch {
            token,
            expires_at,
            count: ids.len(),
        })
    }
    pub fn pending_deletions(&self) -> Result<Vec<DeleteBatch>> {
        let mut q=self.connection.prepare("SELECT token,expires_at,count(*) FROM pending_deletions GROUP BY token,expires_at ORDER BY expires_at")?;
        Ok(q.query_map([], |r| {
            Ok(DeleteBatch {
                token: r.get(0)?,
                expires_at: r.get(1)?,
                count: r.get::<_, i64>(2)? as usize,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    #[cfg(test)]
    pub fn undo_inbox_deletion(&mut self, token: &str, now: i64) -> Result<()> {
        let tx = self.connection.transaction()?;
        let n = tx.execute(
            "DELETE FROM pending_deletions WHERE token=?1 AND expires_at>?2",
            params![token, now],
        )?;
        if n == 0 {
            return Err(Error::InvalidCapture);
        }
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'delete_undone',?2)",
            params![
                chrono::Local::now().to_rfc3339(),
                serde_json::json!({"token":token}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    #[cfg(test)]
    pub fn restore_failed_deletion(&mut self, token: &str) -> Result<()> {
        let tx = self.connection.transaction()?;
        tx.execute("DELETE FROM pending_deletions WHERE token=?1", [token])?;
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'delete_failed',?2)",
            params![
                chrono::Local::now().to_rfc3339(),
                serde_json::json!({"token":token}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    #[cfg(test)]
    pub fn finish_inbox_deletion(
        &mut self,
        token: &str,
        now: i64,
        recycle: impl FnOnce(&[Item]) -> Result<()>,
    ) -> Result<Vec<Item>> {
        let mut q = self
            .connection
            .prepare("SELECT item_id FROM pending_deletions WHERE token=?1 AND expires_at<=?2")?;
        let ids = q
            .query_map(params![token, now], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(q);
        if ids.is_empty() {
            return Err(Error::InvalidCapture);
        }
        let items = ids
            .iter()
            .map(|id| self.item(id)?.ok_or(Error::InvalidCapture))
            .collect::<Result<Vec<_>>>()?;
        let tx = self.connection.transaction()?;
        for id in &ids {
            let n=tx.execute("DELETE FROM items WHERE id=?1 AND status='inbox' AND EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id AND p.token=?2)",params![id,token])?;
            if n != 1 {
                return Err(Error::InvalidCapture);
            }
            tx.execute("UPDATE items SET related_item_id=NULL,updated_at=?2 WHERE related_item_id=?1 AND status='inbox'",params![id,chrono::Local::now().to_rfc3339()])?;
        }
        tx.execute(
            "INSERT INTO events(ts,type,payload) VALUES(?1,'discarded',?2)",
            params![
                chrono::Local::now().to_rfc3339(),
                serde_json::json!({"ids":ids}).to_string()
            ],
        )?;
        recycle(&items)?;
        tx.commit()?;
        Ok(items)
    }
}
// Source URL editing is metadata only; opening remains separately guarded.
fn url_for_edit(value: &str) -> Result<()> {
    if value.chars().any(char::is_control)
        || (!value.starts_with("http://") && !value.starts_with("https://"))
    {
        return Err(Error::InvalidCapture);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::Capture;
    fn capture() -> Capture {
        Capture {
            kind: Kind::Text,
            text: "Original 中文".into(),
            html: None,
            png: None,
            file: None,
            note: "旧备注".into(),
            topic: "甲".into(),
            source: Source::default(),
            related_item_id: None,
        }
    }
    fn edit(i: &Item) -> ItemEdit {
        ItemEdit {
            id: i.id.clone(),
            expected_updated_at: i.updated_at.clone(),
            edit_content: false,
            content_text: i.content_text.clone(),
            content_md: i.content_md.clone(),
            note: i.note.clone(),
            topic: i.topic.clone(),
            source: i.source.clone(),
            related_item_id: i.related_item_id.clone(),
        }
    }
    #[test]
    fn explicit_edit_and_related_labels_cannot_reintroduce_browser_tab_counts() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("source-edit.db")).unwrap();
        let mut c = capture();
        c.source.app = "msedge.exe".into();
        c.source.title = "Page".into();
        let item = store.add_capture(folder.path(), c).unwrap();
        store.connection.execute(
            "UPDATE items SET source_title='Old page 和另外 8 个页面',source_window='Old page and 9 more pages - Microsoft Edge' WHERE id=?1",
            [&item.id],
        ).unwrap();
        let old = store.item(&item.id).unwrap().unwrap();
        let mut change = edit(&old);
        change.source.app = "notes.exe".into();
        change.source.title = "New page 和另外 8 个页面 - Microsoft Edge".into();
        let saved = store.edit_inbox_item(&change).unwrap();
        assert_eq!(saved.source.title, "New page");
        assert_eq!(saved.source.window, "Old page");
        assert_eq!(saved.source.app, "msedge.exe");
        assert_eq!(saved.content_text, old.content_text);
        assert_eq!(saved.note, old.note);
        store.connection.execute(
            "UPDATE items SET content_text='',source_title='Related page and 1 more tab - Microsoft Edge' WHERE id=?1",
            [&item.id],
        ).unwrap();
        let related = store.related_inbox_choices().unwrap();
        assert_eq!(related[0].label, "Related page");
        assert_eq!(
            store.item(&item.id).unwrap().unwrap().source.title,
            "Related page and 1 more tab - Microsoft Edge"
        );
    }

    #[test]
    fn schema_one_upgrade_keeps_existing_content_and_settings() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("v1.db");
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute("INSERT INTO items(id,kind,status,content_text,note,enrich_state,captured_at,updated_at) VALUES('old','text','inbox','保留原文','保留备注','none','2026-10-17','2026-10-17')",[]).unwrap();
        c.execute(
            "INSERT INTO settings(key,value) VALUES('preferences',?1)",
            [serde_json::to_string(&crate::Settings::default()).unwrap()],
        )
        .unwrap();
        drop(c);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.item("old").unwrap().unwrap().content_text, "保留原文");
        assert!(!s.item("old").unwrap().unwrap().content_edited);
        assert_eq!(s.settings().unwrap(), crate::Settings::default());
        assert_eq!(s.pending_deletions().unwrap().len(), 0);
        assert_eq!(
            s.connection
                .pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))
                .unwrap(),
            6
        );
    }
    #[test]
    fn search_pages_beyond_five_hundred_and_escapes_like_metacharacters() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("query.db")).unwrap();
        let tx = s.connection.transaction().unwrap();
        for n in 0..1005 {
            tx.execute("INSERT INTO items(id,kind,status,content_text,note,source_title,topic,enrich_state,captured_at,updated_at) VALUES(?1,'text','inbox',?2,?3,?4,?5,'none','2026-10-17','2026-10-17')",params![format!("id-{n:04}"),if n==0{"literal 50%_\\ test"}else{"plain"},if n==0{"备注关键词"}else{""},if n==1{"来源关键词"}else{""},if n%2==0{"甲"}else{"乙"}]).unwrap();
        }
        tx.commit().unwrap();
        assert_eq!(s.query_inbox("", None, 0, 50).unwrap().total, 1005);
        assert_eq!(s.query_inbox("", None, 1000, 50).unwrap().items.len(), 5);
        assert_eq!(s.query_inbox("50%_\\", None, 0, 50).unwrap().total, 1);
        assert_eq!(
            s.query_inbox("备注关键词", Some("甲"), 0, 50)
                .unwrap()
                .total,
            1
        );
        assert_eq!(s.query_inbox("来源关键词", None, 0, 50).unwrap().total, 1);
        assert_eq!(s.matching_inbox_ids("", Some("乙")).unwrap().len(), 502);
    }
    #[test]
    fn atomic_edit_rejects_stale_invalid_and_batched_values_and_protects_user_markdown() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("edit.db")).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        let mut e = edit(&i);
        e.note = "新备注".into();
        e.edit_content = true;
        e.content_text = "Edited 原文".into();
        e.content_md = "**Edited**".into();
        e.source.url = "file:///unsafe".into();
        assert!(s.edit_inbox_item(&e).is_err());
        assert_eq!(s.item(&i.id).unwrap().unwrap().note, "旧备注");
        e.source.url = "https://example.test/source".into();
        e.source.page = "3".into();
        let saved = s.edit_inbox_item(&e).unwrap();
        assert!(saved.content_edited);
        assert_eq!(saved.source.page, "3");
        assert_eq!(saved.note, "新备注");
        s.set_markdown(&i.id, "late converter", None).unwrap();
        assert_eq!(s.item(&i.id).unwrap().unwrap().content_md, "**Edited**");
        assert!(s.edit_inbox_item(&e).is_err());
        let mut e = edit(&saved);
        e.note = "must not write".into();
        s.connection
            .execute("UPDATE items SET status='batched' WHERE id=?1", [&i.id])
            .unwrap();
        assert!(s.edit_inbox_item(&e).is_err());
        assert_eq!(s.item(&i.id).unwrap().unwrap().note, "新备注");
    }
    #[test]
    fn note_only_edit_preserves_a_concurrent_derived_markdown_result() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("conversion.db")).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        let mut e = edit(&i);
        e.note = "updated note".into();
        s.set_markdown(&i.id, "**derived while dialog was open**", None)
            .unwrap();
        let saved = s.edit_inbox_item(&e).unwrap();
        assert_eq!(saved.content_md, "**derived while dialog was open**");
        assert_eq!(saved.note, "updated note");
        assert!(!saved.content_edited);
    }
    #[test]
    fn related_items_cannot_form_cycles() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("relations.db")).unwrap();
        let a = s.add_capture(d.path(), capture()).unwrap();
        let b = s.add_capture(d.path(), capture()).unwrap();
        let mut e = edit(&a);
        e.related_item_id = Some(b.id.clone());
        s.edit_inbox_item(&e).unwrap();
        let mut e = edit(&b);
        e.related_item_id = Some(a.id);
        assert!(s.edit_inbox_item(&e).is_err());
        e.related_item_id = Some(b.id);
        assert!(s.edit_inbox_item(&e).is_err());
    }
    #[test]
    fn queued_delete_hides_without_deleting_and_survives_restart_for_undo() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("undo.db");
        let mut s = Store::open(&path).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        let batch = s.queue_inbox_deletion(&[i.id.clone()], 5000).unwrap();
        assert_eq!(s.counts().unwrap().inbox, 0);
        assert!(s.item(&i.id).unwrap().is_some());
        assert!(!s.is_inbox(&i.id).unwrap());
        drop(s);
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.pending_deletions().unwrap().len(), 1);
        s.undo_inbox_deletion(&batch.token, 4999).unwrap();
        assert_eq!(s.counts().unwrap().inbox, 1);
        assert_eq!(s.item(&i.id).unwrap().unwrap().note, "旧备注");
    }
    #[test]
    fn expiry_is_enforced_and_success_unlinks_related_inbox_items() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("expiry.db")).unwrap();
        let a = s.add_capture(d.path(), capture()).unwrap();
        let mut c = capture();
        c.related_item_id = Some(a.id.clone());
        let b = s.add_capture(d.path(), c).unwrap();
        let batch = s.queue_inbox_deletion(&[a.id.clone()], 5000).unwrap();
        assert!(
            s.finish_inbox_deletion(&batch.token, 4999, |_| panic!("must not recycle early"))
                .is_err()
        );
        assert!(s.undo_inbox_deletion(&batch.token, 5000).is_err());
        let recycled = s
            .finish_inbox_deletion(&batch.token, 5000, |items| {
                assert_eq!(items[0].id, a.id);
                Ok(())
            })
            .unwrap();
        assert_eq!(recycled.len(), 1);
        assert!(s.item(&a.id).unwrap().is_none());
        assert!(s.item(&b.id).unwrap().unwrap().related_item_id.is_none());
        assert!(s.pending_deletions().unwrap().is_empty());
    }
    #[test]
    fn recycle_error_rolls_back_database_and_failure_restore_makes_item_visible() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("fail.db")).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        let b = s.queue_inbox_deletion(&[i.id.clone()], 0).unwrap();
        assert!(
            s.finish_inbox_deletion(&b.token, 1, |_| Err(std::io::Error::other(
                "synthetic recycle refusal"
            )
            .into()))
                .is_err()
        );
        assert!(s.item(&i.id).unwrap().is_some());
        assert_eq!(s.pending_deletions().unwrap().len(), 1);
        s.restore_failed_deletion(&b.token).unwrap();
        assert_eq!(s.counts().unwrap().inbox, 1);
    }
    #[test]
    fn sql_failure_happens_before_resource_recycling() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("sql-fail.db")).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        let b = s.queue_inbox_deletion(&[i.id.clone()], 0).unwrap();
        s.connection.execute_batch("CREATE TEMP TRIGGER reject_delete BEFORE DELETE ON items BEGIN SELECT RAISE(ABORT,'synthetic DB refusal'); END;").unwrap();
        assert!(
            s.finish_inbox_deletion(&b.token, 1, |_| panic!(
                "must not touch resources after failed SQL"
            ))
            .is_err()
        );
        assert!(s.item(&i.id).unwrap().is_some());
    }
    #[test]
    fn independently_queued_deletions_have_unique_tokens_and_undo_only_one_batch() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("tokens.db")).unwrap();
        let a = s.add_capture(d.path(), capture()).unwrap();
        let b = s.add_capture(d.path(), capture()).unwrap();
        let qa = s.queue_inbox_deletion(&[a.id.clone()], 5000).unwrap();
        let qb = s.queue_inbox_deletion(&[b.id.clone()], 5001).unwrap();
        assert_ne!(qa.token, qb.token);
        assert!(valid_deletion_token(&qa.token));
        assert!(valid_deletion_token(&qb.token));
        s.undo_inbox_deletion(&qb.token, 1000).unwrap();
        assert_eq!(s.counts().unwrap().inbox, 1);
        assert!(s.is_inbox(&b.id).unwrap());
        assert!(!s.is_inbox(&a.id).unwrap());
    }
    #[test]
    fn invalid_batch_delete_is_all_or_nothing() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("batch.db")).unwrap();
        let i = s.add_capture(d.path(), capture()).unwrap();
        assert!(
            s.queue_inbox_deletion(&[i.id.clone(), "missing".into()], 5000)
                .is_err()
        );
        assert!(s.pending_deletions().unwrap().is_empty());
        assert_eq!(s.counts().unwrap().inbox, 1);
        assert!(s.queue_inbox_deletion(&[i.id.clone(), i.id], 5000).is_err());
    }
}

#[cfg(test)]
mod recycle_tests {
    use super::*;
    use crate::items::Capture;
    fn fixture() -> Capture {
        Capture {
            kind: Kind::Text,
            text: "原文 %_".into(),
            html: Some("<p>original</p>".into()),
            png: None,
            file: None,
            note: "完整备注".into(),
            topic: "话题".into(),
            source: Source {
                title: "来源标题".into(),
                url: "https://example.test/source".into(),
                page: "12".into(),
                section: "节".into(),
                ..Default::default()
            },
            related_item_id: None,
        }
    }
    fn content(item: &Item) -> serde_json::Value {
        let mut v = serde_json::to_value(item).unwrap();
        v.as_object_mut().unwrap().remove("updatedAt");
        v
    }
    #[test]
    fn recycle_survives_restart_preserves_all_fields_relations_and_asset_bytes() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("bin.db");
        let mut s = Store::open(&db).unwrap();
        let first = s.add_capture(d.path(), fixture()).unwrap();
        let mut second = fixture();
        second.related_item_id = Some(first.id.clone());
        let second = s.add_capture(d.path(), second).unwrap();
        s.set_markdown(
            &first.id,
            "**Markdown**",
            Some("https://example.test/image"),
        )
        .unwrap();
        let saved = s.item(&first.id).unwrap().unwrap();
        let path = d.path().join(saved.html_path.as_ref().unwrap());
        let bytes = std::fs::read(&path).unwrap();
        let settings = s.settings().unwrap();
        s.move_to_recycle_bin(&[first.id.clone(), second.id.clone()])
            .unwrap();
        assert_eq!(s.counts().unwrap().inbox, 0);
        assert_eq!(s.counts().unwrap().recycle, 2);
        assert!(s.inbox_items().unwrap().is_empty());
        assert!(s.related_inbox_choices().unwrap().is_empty());
        assert_eq!(s.query_recycle_bin("完整备注", 0, 50).unwrap().total, 2);
        assert_eq!(s.query_recycle_bin("%_", 0, 50).unwrap().total, 2);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(
            s.update_source_fields(&first.id, &Source::default())
                .is_err()
        );
        drop(s);
        let mut s = Store::open(&db).unwrap();
        assert_eq!(s.query_recycle_bin("", 0, 50).unwrap().total, 2);
        assert_eq!(
            content(&s.item(&first.id).unwrap().unwrap()),
            content(&saved)
        );
        s.restore_from_recycle_bin(&[second.id.clone(), first.id.clone()])
            .unwrap();
        assert_eq!(s.counts().unwrap().inbox, 2);
        assert_eq!(s.counts().unwrap().recycle, 0);
        assert_eq!(s.query_recycle_bin("", 0, 50).unwrap().total, 0);
        assert_eq!(
            content(&s.item(&first.id).unwrap().unwrap()),
            content(&saved)
        );
        assert_eq!(
            s.item(&second.id).unwrap().unwrap().related_item_id,
            Some(first.id)
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        assert_eq!(s.settings().unwrap(), settings);
    }
    #[test]
    fn recycle_and_restore_batches_are_atomic_on_invalid_ids_and_database_failure() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("atomic.db")).unwrap();
        let a = s.add_capture(d.path(), fixture()).unwrap();
        let b = s.add_capture(d.path(), fixture()).unwrap();
        assert!(
            s.move_to_recycle_bin(&[a.id.clone(), "missing".into()])
                .is_err()
        );
        assert_eq!(s.counts().unwrap().inbox, 2);
        assert!(
            s.move_to_recycle_bin(&[a.id.clone(), a.id.clone()])
                .is_err()
        );
        s.connection.execute_batch("CREATE TEMP TRIGGER fail_trash_event BEFORE INSERT ON events WHEN NEW.type='item_trashed' BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        assert!(
            s.move_to_recycle_bin(&[a.id.clone(), b.id.clone()])
                .is_err()
        );
        assert_eq!(s.counts().unwrap().inbox, 2);
        s.connection
            .execute_batch("DROP TRIGGER fail_trash_event")
            .unwrap();
        s.move_to_recycle_bin(&[a.id.clone(), b.id.clone()])
            .unwrap();
        assert!(
            s.restore_from_recycle_bin(&[a.id.clone(), "missing".into()])
                .is_err()
        );
        assert_eq!(s.query_recycle_bin("", 0, 50).unwrap().total, 2);
        s.connection.execute_batch("CREATE TEMP TRIGGER fail_restore_event BEFORE INSERT ON events WHEN NEW.type='item_restored' BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        assert!(
            s.restore_from_recycle_bin(&[a.id.clone(), b.id.clone()])
                .is_err()
        );
        assert_eq!(s.counts().unwrap().inbox, 0);
        assert_eq!(s.query_recycle_bin("", 0, 50).unwrap().total, 2);
    }
    #[test]
    fn recycle_rejects_batched_items_and_freezes_trashed_edits() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("frozen.db")).unwrap();
        let a = s.add_capture(d.path(), fixture()).unwrap();
        let b = s.add_capture(d.path(), fixture()).unwrap();
        s.connection
            .execute("UPDATE items SET status='batched' WHERE id=?1", [&b.id])
            .unwrap();
        assert!(s.move_to_recycle_bin(&[a.id.clone(), b.id]).is_err());
        assert!(s.is_inbox(&a.id).unwrap());
        s.move_to_recycle_bin(&[a.id.clone()]).unwrap();
        assert!(
            s.update_annotation(&a.id, "must not overwrite", "", "", None)
                .is_err()
        );
        s.set_markdown(&a.id, "late converter", None).unwrap();
        assert!(s.item(&a.id).unwrap().unwrap().content_md.is_empty());
        assert!(s.pending_html().unwrap().is_empty());
        assert!(s.move_to_recycle_bin(&[a.id.clone()]).is_err());
        s.restore_from_recycle_bin(&[a.id.clone()]).unwrap();
        assert!(s.restore_from_recycle_bin(&[a.id]).is_err());
    }
    #[test]
    fn schema_two_pending_deletes_become_restorable_items_without_asset_removal() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("legacy.db");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migrations/002_inbox.sql"))
            .unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        c.execute("INSERT INTO items(id,kind,status,content_text,note,html_path,captured_at,updated_at) VALUES('legacy','text','inbox','原文','备注','assets/legacy.html','2026-10-17','2026-10-17')",[]).unwrap();
        c.execute("INSERT INTO pending_deletions(item_id,token,expires_at) VALUES('legacy','old-batch',0)",[]).unwrap();
        std::fs::create_dir(d.path().join("assets")).unwrap();
        std::fs::write(d.path().join("assets/legacy.html"), b"legacy bytes").unwrap();
        drop(c);
        let mut s = Store::open(&db).unwrap();
        assert!(s.pending_deletions().unwrap().is_empty());
        assert_eq!(s.query_recycle_bin("备注", 0, 50).unwrap().total, 1);
        s.restore_from_recycle_bin(&["legacy".into()]).unwrap();
        assert_eq!(s.counts().unwrap().inbox, 1);
        assert_eq!(
            std::fs::read(d.path().join("assets/legacy.html")).unwrap(),
            b"legacy bytes"
        );
    }
    #[test]
    fn recycle_pagination_includes_all_deleted_results_beyond_snapshot_limit() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("paging.db")).unwrap();
        let tx = s.connection.transaction().unwrap();
        for n in 0..1005 {
            tx.execute("INSERT INTO items(id,kind,status,content_text,note,captured_at,updated_at,trashed_at) VALUES(?1,'text','trashed','body',?2,'2026-10-17','2026-10-17','2026-10-17')",params![format!("trash-{n:04}"),if n==0{"older needle"}else{""}]).unwrap();
        }
        tx.commit().unwrap();
        assert_eq!(s.query_recycle_bin("", 1000, 50).unwrap().items.len(), 5);
        assert_eq!(s.query_recycle_bin("older needle", 0, 50).unwrap().total, 1);
        assert!(s.query_recycle_bin("", 0, 101).is_err());
        assert!(s.query_recycle_bin(&"x".repeat(4001), 0, 50).is_err());
    }
    #[test]
    fn user_file_reference_and_file_metadata_remain_unchanged_in_bin_and_after_restore() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("reference.db")).unwrap();
        let original = d.path().join("user-owned.txt");
        std::fs::write(&original, b"user original").unwrap();
        let mut c = fixture();
        c.kind = Kind::File;
        c.html = None;
        c.file = Some(original.clone());
        let i = s.add_capture(d.path(), c).unwrap();
        let before = s
            .connection
            .query_row::<String, _, _>("SELECT file_meta FROM items WHERE id=?1", [&i.id], |r| {
                r.get(0)
            })
            .unwrap();
        s.move_to_recycle_bin(&[i.id.clone()]).unwrap();
        s.restore_from_recycle_bin(&[i.id.clone()]).unwrap();
        assert_eq!(std::fs::read(original).unwrap(), b"user original");
        assert_eq!(
            s.connection
                .query_row::<String, _, _>(
                    "SELECT file_meta FROM items WHERE id=?1",
                    [&i.id],
                    |r| r.get(0)
                )
                .unwrap(),
            before
        );
    }
}
