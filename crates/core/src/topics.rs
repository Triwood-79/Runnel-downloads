use crate::{Error, Result, Store};
use rusqlite::{Transaction, params};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum TopicChange {
    Select { name: String },
    Create { name: String },
    Rename { name: String, replacement: String },
    Delete { name: String },
}

fn new_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(Error::InvalidSetting);
    }
    Ok(name)
}

impl Store {
    pub(super) fn register_capture_topic(tx: &Transaction<'_>, name: &str) -> Result<()> {
        if !name.is_empty() {
            tx.execute(
                "INSERT OR IGNORE INTO settings(key,value) VALUES('capture-topic:' || ?1,?1)",
                [name],
            )?;
        }
        Ok(())
    }

    pub fn capture_topics(&self) -> Result<Vec<String>> {
        let settings = self.settings()?;
        let mut query = self.connection.prepare(
            "SELECT value AS topic FROM settings WHERE key LIKE 'capture-topic:%'
             UNION SELECT topic FROM items WHERE topic <> ''
             UNION SELECT ?1 WHERE ?1 <> ''
             ORDER BY topic COLLATE NOCASE, topic",
        )?;
        Ok(query
            .query_map([settings.current_topic], |row| row.get(0))?
            .collect::<std::result::Result<_, _>>()?)
    }

    pub fn has_capture_topic(&self, name: &str) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key='capture-topic:' || ?1)
                 OR EXISTS(SELECT 1 FROM items WHERE topic=?1)",
            [name],
            |row| row.get::<_, bool>(0),
        )? || self.settings()?.current_topic == name)
    }

    pub fn manage_capture_topic(&mut self, change: &TopicChange) -> Result<()> {
        let mut settings = self.settings()?;
        match change {
            TopicChange::Select { name } => {
                if !name.is_empty() && !self.has_capture_topic(name)? {
                    return Err(Error::TopicUnavailable);
                }
                settings.current_topic.clone_from(name);
                self.save_settings(&settings)
            }
            TopicChange::Create { name } => {
                let name = new_name(name)?;
                if self.has_capture_topic(name)? {
                    return Err(Error::TopicExists);
                }
                settings.current_topic = name.to_owned();
                self.save_settings(&settings)
            }
            TopicChange::Rename { name, replacement } => {
                let replacement = new_name(replacement)?;
                if name == replacement {
                    return Ok(());
                }
                if self.has_capture_topic(replacement)? {
                    return Err(Error::TopicExists);
                }
                self.replace_capture_topic(name, replacement, settings)
            }
            TopicChange::Delete { name } => self.replace_capture_topic(name, "", settings),
        }
    }

    fn replace_capture_topic(
        &mut self,
        name: &str,
        replacement: &str,
        mut settings: crate::Settings,
    ) -> Result<()> {
        if name.is_empty() || !self.has_capture_topic(name)? {
            return Err(Error::TopicUnavailable);
        }
        if settings.current_topic == name {
            settings.current_topic = replacement.to_owned();
        }
        let tx = self.connection.transaction()?;
        // Batch snapshots and generated packs have their own immutable copy.
        // Update the reusable item so it has the new association if it returns to the inbox.
        tx.execute(
            "UPDATE items SET topic=?2,updated_at=?3 WHERE topic=?1",
            params![name, replacement, chrono::Local::now().to_rfc3339()],
        )?;
        tx.execute(
            "DELETE FROM settings WHERE key='capture-topic:' || ?1",
            [name],
        )?;
        Self::register_capture_topic(&tx, replacement)?;
        Self::write_settings(&tx, &settings)?;
        tx.commit()?;
        Ok(())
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

    #[test]
    fn rename_and_remove_topics_preserve_materials_and_frozen_batches() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let mut store = Store::open(&root.join("topics.db")).unwrap();
        store
            .manage_capture_topic(&TopicChange::Create {
                name: "  Original  ".into(),
            })
            .unwrap();
        store
            .manage_capture_topic(&TopicChange::Create {
                name: "Unrelated".into(),
            })
            .unwrap();
        store
            .manage_capture_topic(&TopicChange::Select {
                name: "Original".into(),
            })
            .unwrap();
        let create_capture = |text: &str, topic: &str| Capture {
            kind: Kind::Note,
            text: text.into(),
            html: None,
            png: None,
            file: None,
            source: Source::default(),
            note: "Saved note".into(),
            topic: topic.into(),
            related_item_id: None,
        };
        let active = store
            .add_capture(root, create_capture("Keep this material", "Original"))
            .unwrap();
        let frozen = store
            .add_capture(root, create_capture("Frozen copy", "Original"))
            .unwrap();
        let legacy = store
            .add_capture(root, create_capture("Kept in trash", "Legacy only"))
            .unwrap();
        store.move_to_recycle_bin(&[legacy.id.clone()]).unwrap();

        assert_eq!(
            store.capture_topics().unwrap(),
            ["Legacy only", "Original", "Unrelated"]
        );
        let batch = store
            .seal_batch(
                root,
                &SealRequest {
                    items: vec![SelectedItem {
                        id: frozen.id.clone(),
                        expected_updated_at: frozen.updated_at,
                    }],
                    title: "Sealed test".into(),
                    instruction: "Use this record".into(),
                    template_id: None,
                    language: "en".into(),
                    purpose: String::new(),
                },
            )
            .unwrap();
        let pack_path = root.join(&batch.batch.pack_dir).join("context.md");
        let before = std::fs::read(&pack_path).unwrap();

        assert!(matches!(
            store.manage_capture_topic(&TopicChange::Rename {
                name: "Original".into(),
                replacement: "Unrelated".into()
            }),
            Err(Error::TopicExists)
        ));
        assert_eq!(store.item(&active.id).unwrap().unwrap().topic, "Original");

        store
            .manage_capture_topic(&TopicChange::Rename {
                name: "Original".into(),
                replacement: "Renamed".into(),
            })
            .unwrap();
        assert_eq!(
            store.capture_topics().unwrap(),
            ["Legacy only", "Renamed", "Unrelated"]
        );
        assert_eq!(store.settings().unwrap().current_topic, "Renamed");
        assert_eq!(store.item(&frozen.id).unwrap().unwrap().topic, "Renamed");
        assert_eq!(
            store.batch_detail(&batch.batch.id).unwrap().items[0]
                .item
                .topic,
            "Original"
        );

        store.connection.execute_batch(
            "CREATE TRIGGER reject_topic_removal BEFORE DELETE ON settings
             WHEN OLD.key='capture-topic:Renamed' BEGIN SELECT RAISE(ABORT,'fixture rollback'); END;"
        ).unwrap();
        let remove = TopicChange::Delete {
            name: "Renamed".into(),
        };
        assert!(store.manage_capture_topic(&remove).is_err());
        assert_eq!(store.item(&active.id).unwrap().unwrap().topic, "Renamed");
        assert_eq!(store.settings().unwrap().current_topic, "Renamed");
        store
            .connection
            .execute_batch("DROP TRIGGER reject_topic_removal;")
            .unwrap();

        store.manage_capture_topic(&remove).unwrap();
        assert!(!store.has_capture_topic("Renamed").unwrap());
        assert_eq!(store.settings().unwrap().current_topic, "");
        let kept = store.item(&active.id).unwrap().unwrap();
        assert_eq!(kept.topic, "");
        assert_eq!(kept.content_text, active.content_text);
        assert_eq!(kept.note, active.note);
        assert_eq!(std::fs::read(&pack_path).unwrap(), before);
        store.unseal_batch(&batch.batch.id, false).unwrap();
        assert_eq!(store.item(&frozen.id).unwrap().unwrap().topic, "");

        store
            .manage_capture_topic(&TopicChange::Delete {
                name: "Legacy only".into(),
            })
            .unwrap();
        store
            .restore_from_recycle_bin(&[legacy.id.clone()])
            .unwrap();
        assert_eq!(store.item(&legacy.id).unwrap().unwrap().topic, "");
        assert_eq!(store.capture_topics().unwrap(), ["Unrelated"]);
    }
}
