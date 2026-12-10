/// Deferred until real usage or user demand justifies bringing results back.
pub const RESULT_RETURN_ENABLED: bool = cfg!(feature = "result-return");
pub mod batches;
mod onboarding;
pub mod capture;
pub mod cleanup;
pub mod inbox;
pub mod items;
pub mod library;
pub mod pack;
pub mod receipt;
pub mod receipt_files;
pub mod result_locations;
pub mod templates;
pub mod topics;
pub mod verification;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Database operation failed: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Stored settings are invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unsupported setting value")]
    InvalidSetting,
    #[error("topic_exists")]
    TopicExists,
    #[error("topic_unavailable")]
    TopicUnavailable,
    #[error("This database was created by a newer application")]
    NewerSchema,
    #[error("Capture is invalid or no longer editable")]
    InvalidCapture,
    #[error("Batch changed, its files are unavailable, or the request is invalid")]
    InvalidBatch,
    #[error("Selected materials changed before sealing")]
    BatchSelectionChanged,
    #[error("Context pack files could not be read or written")]
    BatchFilesUnavailable,
    #[error("cleanup_blocked:{0}")]
    CleanupBlocked(String),
    #[error("invalid_receipt")]
    InvalidReceipt,
    #[error("batch_mismatch")]
    ReceiptBatchMismatch,
    #[error("stale_preview")]
    StaleReceipt,
    #[error("Asset operation failed: {0}")]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub paused: bool,
    pub current_topic: String,
    pub autostart: bool,
    pub restore_clipboard: bool,
    pub selection_toolbar: bool,
    pub dim_background: bool,
    pub browser_context_menu: bool,
    #[serde(default)]
    pub capture_ui_version: u8,
    pub excluded_apps: Vec<String>,
    pub hotkeys: Hotkeys,
    pub handoff_mode: String,
    pub pack_language: String,
    pub standing_instructions: String,
    pub export_directory: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "system".into(),
            theme: "system".into(),
            paused: false,
            current_topic: String::new(),
            autostart: false,
            restore_clipboard: true,
            selection_toolbar: false,
            dim_background: true,
            browser_context_menu: true,
            capture_ui_version: 2,
            excluded_apps: [
                "1Password.exe",
                "KeePass.exe",
                "KeePassXC.exe",
                "Bitwarden.exe",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            hotkeys: Hotkeys::default(),
            handoff_mode: "chat".into(),
            pack_language: "system".into(),
            standing_instructions: String::new(),
            export_directory: String::new(),
        }
    }
}
impl Settings {
    // Upgrade old shipped shortcuts once; preserve custom bindings and all data.
    pub fn upgrade_capture_ui(&mut self) {
        if self.capture_ui_version == 0 {
            if self.hotkeys.selected == "Alt+Shift+C" {
                self.hotkeys.selected.clear();
            }
            if self.hotkeys.annotated == "Alt+Shift+A" {
                self.hotkeys.annotated.clear();
            }
            if self.hotkeys.screenshot == "Alt+Shift+S" {
                self.hotkeys.screenshot = "Ctrl+~".into();
            }
            self.capture_ui_version = 1;
        }
        if self.capture_ui_version == 1 {
            // D-015: enable the explicit text entry once, preserving custom bindings.
            let default_key = capture::parse_hotkey("Alt+Shift+A");
            let reserved = self.hotkeys.values()[1..]
                .iter()
                .any(|key| !key.trim().is_empty() && capture::parse_hotkey(key) == default_key);
            if self.hotkeys.selected.trim().is_empty() && !reserved {
                self.hotkeys.selected = "Alt+Shift+A".into();
            }
            self.selection_toolbar = false;
            self.capture_ui_version = 2;
        }
    }
    pub fn validate(&self) -> Result<()> {
        if !["system", "en", "zh-CN"].contains(&self.language.as_str())
            || !["system", "light", "dark"].contains(&self.theme.as_str())
            || !["chat", "local"].contains(&self.handoff_mode.as_str())
            || !["system", "en", "zh-CN"].contains(&self.pack_language.as_str())
            || self.export_directory.len() > 32768
            || self.standing_instructions.len() > 1024 * 1024
            || self.current_topic.chars().count() > 120
        {
            return Err(Error::InvalidSetting);
        }
        let keys = self
            .hotkeys
            .values()
            .iter()
            .filter(|key| !key.trim().is_empty())
            .map(|key| capture::parse_hotkey(key))
            .collect::<Option<Vec<_>>>()
            .ok_or(Error::InvalidSetting)?;
        for (i, key) in keys.iter().enumerate() {
            if keys[..i].contains(key) {
                return Err(Error::InvalidSetting);
            }
        }
        if self.excluded_apps.len() > 128
            || self.excluded_apps.iter().any(|s| {
                s.is_empty() || s.len() > 128 || (s.contains('/') || s.contains(char::from(92)))
            })
        {
            return Err(Error::InvalidSetting);
        }
        Ok(())
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub inbox: i64,
    pub batches: i64,
    pub recycle: i64,
}

pub struct Store {
    connection: Connection,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > 6 {
            return Err(Error::NewerSchema);
        }
        if version < 1 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/001_initial.sql"))?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if version < 2 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/002_inbox.sql"))?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if version < 3 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/003_recycle_bin.sql"))?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        if version < 4 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/004_batches.sql"))?;
            templates::seed(&tx)?;
            tx.pragma_update(None, "user_version", 4)?;
            tx.commit()?;
        }
        if version < 5 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/005_handoff_stages.sql"))?;
            tx.pragma_update(None, "user_version", 5)?;
            tx.commit()?;
        }
        if version < 6 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../migrations/006_cleanup.sql"))?;
            tx.pragma_update(None, "user_version", 6)?;
            tx.commit()?;
        }
        let mut store = Self { connection };
        store.initialize_onboarding()?;
        Ok(store)
    }
    pub fn settings(&self) -> Result<Settings> {
        use rusqlite::OptionalExtension;
        let value: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = 'preferences'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let settings: Settings = match value {
            Some(json) => serde_json::from_str(&json)?,
            None => Settings::default(),
        };
        settings.validate()?;
        Ok(settings)
    }
    pub fn save_settings(&mut self, settings: &Settings) -> Result<()> {
        let tx = self.connection.transaction()?;
        Self::write_settings(&tx, settings)?;
        tx.commit()?;
        Ok(())
    }

    fn write_settings(tx: &rusqlite::Transaction<'_>, settings: &Settings) -> Result<()> {
        settings.validate()?;
        let json = serde_json::to_string(settings)?;
        tx.execute("INSERT INTO settings(key,value) VALUES('preferences',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![json])?;
        Self::register_capture_topic(tx, &settings.current_topic)?;
        Ok(())
    }

    pub fn counts(&self) -> Result<Counts> {
        Ok(Counts {
            inbox: self.connection.query_row(
                "SELECT COUNT(*) FROM items WHERE status='inbox' AND NOT EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id)",
                [],
                |r| r.get(0),
            )?,
            recycle: self.connection.query_row("SELECT COUNT(*) FROM items WHERE status='trashed'", [], |r| r.get(0))?,
            batches: self
                .connection
                .query_row("SELECT COUNT(*) FROM batches", [], |r| r.get(0))?,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_reopens_without_losing_preferences() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture.db");
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.counts().unwrap().inbox, 0);
        let mut settings = store.settings().unwrap();
        settings.language = "zh-CN".into();
        settings.current_topic = "旅行 café".into();
        store.save_settings(&settings).unwrap();
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.settings().unwrap(), settings);
        assert_eq!(
            reopened
                .connection
                .pragma_query_value::<String, _>(None, "journal_mode", |r| r.get(0))
                .unwrap(),
            "wal"
        );
    }
    #[test]
    fn invalid_update_preserves_previous_values() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(&folder.path().join("fixture.db")).unwrap();
        let original = Settings::default();
        store.save_settings(&original).unwrap();
        let mut invalid = original.clone();
        invalid.language = "unknown".into();
        assert!(matches!(
            store.save_settings(&invalid),
            Err(Error::InvalidSetting)
        ));
        assert_eq!(store.settings().unwrap(), original);
    }
    #[test]
    fn future_schema_is_rejected() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("future.db");
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        assert!(matches!(Store::open(&path), Err(Error::NewerSchema)));
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Hotkeys {
    pub selected: String,
    pub annotated: String,
    pub screenshot: String,
    pub thought: String,
}
impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            selected: "Alt+Shift+A".into(),
            annotated: String::new(),
            screenshot: "Ctrl+~".into(),
            thought: "Alt+Shift+N".into(),
        }
    }
}
impl Hotkeys {
    pub fn values(&self) -> [&str; 4] {
        [
            &self.selected,
            &self.annotated,
            &self.screenshot,
            &self.thought,
        ]
    }
}

#[cfg(test)]
mod compatibility_tests {
    use super::*;
    #[test]
    fn m1_preferences_gain_capture_defaults_without_data_loss() {
        let old = r#"{"language":"zh-CN","theme":"dark","paused":true,"currentTopic":"旅行","autostart":false}"#;
        let value: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(value.current_topic, "旅行");
        assert!(value.restore_clipboard);
        assert_eq!(value.excluded_apps.len(), 4);
        value.validate().unwrap();
    }
    #[test]
    fn missing_capture_version_still_migrates_legacy_hotkeys() {
        let old = r#"{"hotkeys":{"selected":"Alt+Shift+C","annotated":"Alt+Shift+A","screenshot":"Alt+Shift+S","thought":"Alt+Shift+N"},"selectionToolbar":true}"#;
        let mut settings: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.capture_ui_version, 0);
        settings.upgrade_capture_ui();
        assert_eq!(settings.hotkeys.selected, "Alt+Shift+A");
        assert_eq!(settings.hotkeys.annotated, "");
        assert_eq!(settings.hotkeys.screenshot, "Ctrl+~");
        assert!(!settings.selection_toolbar);
        settings.validate().unwrap();
    }
    #[test]
    fn old_shortcuts_upgrade_once_and_preserve_custom_bindings() {
        let mut value = Settings::default();
        value.capture_ui_version = 0;
        value.hotkeys.selected = "Alt+Shift+C".into();
        value.hotkeys.annotated = "Alt+Shift+A".into();
        value.hotkeys.screenshot = "Alt+Shift+S".into();
        value.current_topic = "保留".into();
        value.upgrade_capture_ui();
        assert_eq!(value.hotkeys.selected, "Alt+Shift+A");
        assert_eq!(value.hotkeys.annotated, "");
        assert_eq!(value.hotkeys.screenshot, "Ctrl+~");
        assert_eq!(value.current_topic, "保留");
        value.hotkeys.selected = "Alt+Shift+C".into();
        value.upgrade_capture_ui();
        assert_eq!(value.hotkeys.selected, "Alt+Shift+C");
        value.capture_ui_version = 0;
        value.hotkeys.annotated = "Ctrl+J".into();
        value.upgrade_capture_ui();
        assert_eq!(value.hotkeys.annotated, "Ctrl+J");
        value.validate().unwrap();
    }
    #[test]
    fn explicit_text_entry_upgrade_preserves_later_choices_and_custom_keys() {
        let mut value = Settings::default();
        value.capture_ui_version = 1;
        value.hotkeys.selected.clear();
        value.selection_toolbar = true;
        value.upgrade_capture_ui();
        assert_eq!(value.hotkeys.selected, "Alt+Shift+A");
        assert!(!value.selection_toolbar);
        assert_eq!(value.capture_ui_version, 2);
        value.hotkeys.selected.clear();
        value.selection_toolbar = true;
        value.upgrade_capture_ui();
        assert!(value.hotkeys.selected.is_empty());
        assert!(value.selection_toolbar);
        value.capture_ui_version = 1;
        value.hotkeys.selected = "Ctrl+J".into();
        value.upgrade_capture_ui();
        assert_eq!(value.hotkeys.selected, "Ctrl+J");
        value.validate().unwrap();
    }
    #[test]
    fn explicit_entry_does_not_steal_another_custom_action() {
        let mut value = Settings::default();
        value.capture_ui_version = 1;
        value.hotkeys.selected.clear();
        value.hotkeys.annotated = "shift+alt+a".into();
        value.upgrade_capture_ui();
        assert!(value.hotkeys.selected.is_empty());
        assert_eq!(value.hotkeys.annotated, "shift+alt+a");
        value.validate().unwrap();
    }
    #[test]
    fn duplicate_custom_hotkeys_cannot_be_saved() {
        let mut value = Settings::default();
        value.hotkeys.thought = "control+`".into();
        assert!(value.validate().is_err());
    }
}
