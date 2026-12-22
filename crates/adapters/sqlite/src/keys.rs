use crate::{failed, lock, millis_since_epoch, time_from};
use application::ports::{Keys, StorageFailed};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    sync::{Arc, Mutex},
    time::SystemTime,
};

pub struct SqliteKeys(Arc<Mutex<Connection>>);

impl SqliteKeys {
    pub(crate) fn sharing(connection: Arc<Mutex<Connection>>) -> Self {
        Self(connection)
    }
}

impl Keys for SqliteKeys {
    fn password_hash(&self) -> Result<Option<String>, StorageFailed> {
        lock(&self.0)
            .query_row("SELECT hash FROM password WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failed)
    }

    fn keep_first_password(&self, hash: &str) -> Result<bool, StorageFailed> {
        let kept = lock(&self.0)
            .execute(
                "INSERT OR IGNORE INTO password (id, hash) VALUES (1, ?1)",
                params![hash],
            )
            .map_err(failed)?;
        Ok(kept == 1)
    }

    fn start_session(&self, digest: &str, started_at: SystemTime) -> Result<(), StorageFailed> {
        let started_at = millis_since_epoch(started_at)?;
        lock(&self.0)
            .execute(
                "INSERT INTO sessions (digest, started_at_ms) VALUES (?1, ?2)",
                params![digest, started_at],
            )
            .map_err(failed)?;
        Ok(())
    }

    fn session_started(&self, digest: &str) -> Result<Option<SystemTime>, StorageFailed> {
        lock(&self.0)
            .query_row(
                "SELECT started_at_ms FROM sessions WHERE digest = ?1",
                params![digest],
                |row| time_from(0, row.get(0)?),
            )
            .optional()
            .map_err(failed)
    }

    fn end_session(&self, digest: &str) -> Result<(), StorageFailed> {
        lock(&self.0)
            .execute("DELETE FROM sessions WHERE digest = ?1", params![digest])
            .map_err(failed)?;
        Ok(())
    }

    fn end_all_sessions(&self) -> Result<(), StorageFailed> {
        lock(&self.0)
            .execute("DELETE FROM sessions", [])
            .map_err(failed)?;
        Ok(())
    }

    fn forget_password(&self) -> Result<(), StorageFailed> {
        lock(&self.0)
            .execute_batch("BEGIN; DELETE FROM sessions; DELETE FROM password; COMMIT;")
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDevices;
    use std::time::{Duration, UNIX_EPOCH};
    use tempfile::TempDir;

    fn at(millis: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn opened(folder: &TempDir) -> SqliteKeys {
        SqliteDevices::open(&folder.path().join("home.db"))
            .unwrap()
            .keys()
    }

    #[test]
    fn only_the_first_password_is_kept_and_it_is_still_there_after_a_restart() {
        let folder = TempDir::new().unwrap();
        let keys = opened(&folder);
        assert_eq!(keys.password_hash(), Ok(None));

        assert_eq!(keys.keep_first_password("first hash"), Ok(true));
        assert_eq!(keys.keep_first_password("second hash"), Ok(false));

        assert_eq!(
            opened(&folder).password_hash(),
            Ok(Some("first hash".to_owned()))
        );
    }

    #[test]
    fn sessions_are_kept_by_digest_with_when_they_started_until_ended() {
        let folder = TempDir::new().unwrap();
        let keys = opened(&folder);

        keys.start_session("first", at(1_000)).unwrap();
        keys.start_session("second", at(2_000)).unwrap();
        keys.end_session("first").unwrap();
        keys.end_session("unknown").unwrap();

        let keys = opened(&folder);
        assert_eq!(keys.session_started("first"), Ok(None));
        assert_eq!(keys.session_started("second"), Ok(Some(at(2_000))));
        assert_eq!(keys.session_started("third"), Ok(None));
    }

    #[test]
    fn every_session_can_be_ended_at_once() {
        let folder = TempDir::new().unwrap();
        let keys = opened(&folder);
        keys.keep_first_password("hash").unwrap();
        keys.start_session("first", at(1_000)).unwrap();
        keys.start_session("second", at(2_000)).unwrap();

        keys.end_all_sessions().unwrap();

        assert_eq!(keys.session_started("first"), Ok(None));
        assert_eq!(keys.session_started("second"), Ok(None));
        assert_eq!(keys.password_hash(), Ok(Some("hash".to_owned())));
    }

    #[test]
    fn forgetting_the_password_ends_every_session_and_lets_a_new_one_be_kept() {
        let folder = TempDir::new().unwrap();
        let keys = opened(&folder);
        keys.keep_first_password("hash").unwrap();
        keys.start_session("first", at(1_000)).unwrap();

        keys.forget_password().unwrap();

        assert_eq!(keys.password_hash(), Ok(None));
        assert_eq!(keys.session_started("first"), Ok(None));
        assert_eq!(keys.keep_first_password("new hash"), Ok(true));
    }

    #[test]
    fn a_session_started_before_1970_cannot_be_kept() {
        let folder = TempDir::new().unwrap();

        let kept = opened(&folder).start_session("first", UNIX_EPOCH - Duration::from_secs(1));

        assert!(kept.is_err());
    }
}
