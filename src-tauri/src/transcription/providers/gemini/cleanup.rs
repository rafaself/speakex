use crate::history_database::HistoryDatabase;
use crate::transcription::TranscriptionProviderError;
use rusqlite::{params, Connection};
use std::time::{SystemTime, UNIX_EPOCH};

const RETRY_INTERVAL_SECONDS: i64 = 15 * 60;
const FILE_EXPIRATION_SECONDS: i64 = 48 * 60 * 60;
const PENDING_LIMIT: i64 = 128;
const RECOVERY_BATCH: i64 = 2;

#[derive(Clone)]
pub(super) struct CleanupJournal(HistoryDatabase);

impl CleanupJournal {
    pub(super) fn new(database: HistoryDatabase) -> Self {
        Self(database)
    }

    pub(super) fn track(&self, name: &str) -> Result<(), TranscriptionProviderError> {
        self.track_at(name, now())
    }

    fn track_at(&self, name: &str, now: i64) -> Result<(), TranscriptionProviderError> {
        let mut connection = self.open()?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(journal_error)?;
        Self::prune(&transaction, now)?;
        let inserted = transaction
            .execute(
                "INSERT INTO gemini_pending_cleanup (remote_name, retry_at, expires_at)
                 SELECT ?1, ?2, ?3 WHERE (SELECT count(*) FROM gemini_pending_cleanup) < ?4",
                params![
                    name,
                    now + RETRY_INTERVAL_SECONDS,
                    now + FILE_EXPIRATION_SECONDS,
                    PENDING_LIMIT
                ],
            )
            .map_err(journal_error)?;
        transaction.commit().map_err(journal_error)?;
        if inserted == 0 {
            return Err("Too many uploads are awaiting Gemini cleanup. Try again later.".into());
        }
        Ok(())
    }

    pub(super) fn due(&self) -> Result<Vec<String>, TranscriptionProviderError> {
        self.due_at(now())
    }

    fn due_at(&self, now: i64) -> Result<Vec<String>, TranscriptionProviderError> {
        let connection = self.open()?;
        Self::prune(&connection, now)?;
        let mut statement = connection
            .prepare(
                "SELECT remote_name FROM gemini_pending_cleanup
                 WHERE retry_at <= ?1 ORDER BY retry_at, remote_name LIMIT ?2",
            )
            .map_err(journal_error)?;
        let rows = statement
            .query_map(params![now, RECOVERY_BATCH], |row| row.get(0))
            .map_err(journal_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(journal_error)
    }

    pub(super) fn claim(&self, name: &str) -> Result<bool, TranscriptionProviderError> {
        self.claim_at(name, now())
    }

    fn claim_at(&self, name: &str, now: i64) -> Result<bool, TranscriptionProviderError> {
        self.open()?
            .execute(
                "UPDATE gemini_pending_cleanup SET retry_at = ?3
                 WHERE remote_name = ?1 AND retry_at <= ?2 AND expires_at > ?2",
                params![name, now, now + RETRY_INTERVAL_SECONDS],
            )
            .map(|rows| rows == 1)
            .map_err(journal_error)
    }

    pub(super) fn defer(
        &self,
        name: &str,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), TranscriptionProviderError> {
        self.defer_at(name, retry_after_seconds, now())
    }

    fn defer_at(
        &self,
        name: &str,
        retry_after_seconds: Option<u64>,
        now: i64,
    ) -> Result<(), TranscriptionProviderError> {
        // When the delay cannot be interpreted safely, rely on the provider's expiry.
        let delay = retry_after_seconds
            .unwrap_or(FILE_EXPIRATION_SECONDS as u64)
            .min(FILE_EXPIRATION_SECONDS as u64);
        self.open()?
            .execute(
                "UPDATE gemini_pending_cleanup SET retry_at = MIN(expires_at, MAX(retry_at, ?2))
                 WHERE remote_name = ?1",
                params![name, now + delay as i64],
            )
            .map_err(journal_error)?;
        Ok(())
    }

    pub(super) fn forget(&self, name: &str) -> Result<(), TranscriptionProviderError> {
        self.open()?
            .execute(
                "DELETE FROM gemini_pending_cleanup WHERE remote_name = ?1",
                [name],
            )
            .map_err(journal_error)?;
        Ok(())
    }

    fn prune(connection: &Connection, now: i64) -> Result<(), TranscriptionProviderError> {
        connection
            .execute(
                "DELETE FROM gemini_pending_cleanup WHERE expires_at <= ?1",
                [now],
            )
            .map_err(journal_error)?;
        Ok(())
    }

    fn open(&self) -> Result<Connection, TranscriptionProviderError> {
        Connection::open_with_flags(self.0.path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(journal_error)
    }
}

fn journal_error(_: rusqlite::Error) -> TranscriptionProviderError {
    "Could not update Gemini cleanup records in the local database.".into()
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn recovery_respects_grace_claims_success_and_expiry_across_instances() {
        let path = std::env::temp_dir().join(format!(
            "speakex-gemini-queue-{}.sqlite",
            std::process::id()
        ));
        let database = HistoryDatabase::from_path(path.clone());
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/migrations/0003_create_gemini_cleanup.sql"
            )))
            .unwrap();
        drop(connection);

        let name = "files/speakex-0123456789abcdef0123456789abcdef";
        CleanupJournal::new(database.clone())
            .track_at(name, 100)
            .unwrap();
        let restarted = CleanupJournal::new(database);
        assert!(restarted.due_at(100).unwrap().is_empty());
        let eligible = 100 + RETRY_INTERVAL_SECONDS;
        assert_eq!(restarted.due_at(eligible).unwrap(), vec![name]);
        assert!(restarted.claim_at(name, eligible).unwrap());
        assert!(!restarted.claim_at(name, eligible).unwrap());
        assert!(restarted.due_at(eligible).unwrap().is_empty());
        assert_eq!(
            restarted.due_at(eligible + RETRY_INTERVAL_SECONDS).unwrap(),
            vec![name]
        );
        restarted.defer_at(name, Some(3600), eligible).unwrap();
        assert!(restarted.due_at(eligible + 3599).unwrap().is_empty());
        assert_eq!(restarted.due_at(eligible + 3600).unwrap(), vec![name]);
        restarted.defer_at(name, None, eligible + 3600).unwrap();
        assert!(restarted.due_at(eligible + 7200).unwrap().is_empty());
        restarted.forget(name).unwrap();
        restarted.track_at(name, 300).unwrap();
        assert!(restarted
            .due_at(300 + FILE_EXPIRATION_SECONDS)
            .unwrap()
            .is_empty());
        assert_eq!(
            restarted
                .open()
                .unwrap()
                .query_row("SELECT count(*) FROM gemini_pending_cleanup", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        fs::remove_file(path).unwrap();
    }
}
