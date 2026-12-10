use crate::{Result, Store};
use rusqlite::params;

impl Store {
    pub(crate) fn initialize_onboarding(&mut self) -> Result<()> {
        // Existing users keep their workflow; only a genuinely new store auto-opens the guide.
        self.connection.execute("INSERT INTO settings(key,value) SELECT 'onboarding_version', CASE WHEN EXISTS(SELECT 1 FROM settings WHERE key='preferences') THEN '1' ELSE '0' END ON CONFLICT(key) DO NOTHING", [])?;
        Ok(())
    }
    pub fn onboarding_version(&self) -> Result<u8> {
        let value: String = self.connection.query_row("SELECT value FROM settings WHERE key='onboarding_version'", [], |row| row.get(0))?;
        value.parse().map_err(|_| crate::Error::InvalidSetting)
    }
    pub fn complete_onboarding(&mut self) -> Result<()> {
        let tx = self.connection.transaction()?;
        let value: String = tx.query_row("SELECT value FROM settings WHERE key='onboarding_version'", [], |row| row.get(0))?;
        if value == "0" {
            tx.execute("UPDATE settings SET value='1' WHERE key='onboarding_version'", [])?;
            tx.execute("INSERT INTO events(ts,type,payload) VALUES(strftime('%Y-%m-%dT%H:%M:%fZ','now'),'onboarding_completed',?1)", params![r#"{"version":1}"#])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_user_guide_survives_reopen_until_explicit_completion() {
        let dir=tempfile::tempdir().unwrap(); let path=dir.path().join("app.db");
        let mut store=Store::open(&path).unwrap();
        assert_eq!(store.onboarding_version().unwrap(),0);
        let settings=store.settings().unwrap(); store.save_settings(&settings).unwrap(); drop(store);
        let mut store=Store::open(&path).unwrap(); assert_eq!(store.onboarding_version().unwrap(),0);
        store.complete_onboarding().unwrap(); store.complete_onboarding().unwrap();
        assert_eq!(store.settings().unwrap(),settings);
        assert_eq!(store.connection.query_row::<i64,_,_>("SELECT COUNT(*) FROM events WHERE type='onboarding_completed'",[],|r|r.get(0)).unwrap(),1);
        drop(store); assert_eq!(Store::open(&path).unwrap().onboarding_version().unwrap(),1);
    }
    #[test]
    fn existing_users_keep_their_settings_and_do_not_auto_open_the_guide() {
        let dir=tempfile::tempdir().unwrap(); let path=dir.path().join("app.db");
        let mut store=Store::open(&path).unwrap(); let mut settings=store.settings().unwrap();
        settings.current_topic="Existing topic".into(); store.save_settings(&settings).unwrap();
        store.connection.execute("DELETE FROM settings WHERE key='onboarding_version'",[]).unwrap(); drop(store);
        let store=Store::open(&path).unwrap(); assert_eq!(store.onboarding_version().unwrap(),1); assert_eq!(store.settings().unwrap(),settings);
    }
    #[test]
    fn failed_completion_event_rolls_back_the_marker() {
        let dir=tempfile::tempdir().unwrap(); let mut store=Store::open(&dir.path().join("app.db")).unwrap();
        store.connection.execute_batch("CREATE TRIGGER fail_guide BEFORE INSERT ON events WHEN NEW.type='onboarding_completed' BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
        assert!(store.complete_onboarding().is_err()); assert_eq!(store.onboarding_version().unwrap(),0);
    }
}
