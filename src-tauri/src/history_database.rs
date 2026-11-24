use rusqlite::{Connection, TransactionBehavior};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug)]
pub struct HistoryDatabase {
    path: PathBuf,
}

impl HistoryDatabase {
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(test)]
    pub fn from_path(path: PathBuf) -> Self {
        Self { path }
    }
}

struct Migration {
    version: i32,
    sql: &'static str,
}

const MIGRATIONS: [Migration; 3] = [
    Migration {
        version: 1,
        sql: include_str!("../migrations/0001_create_transcriptions.sql"),
    },
    Migration {
        version: 2,
        sql: include_str!("../migrations/0002_create_error_logs.sql"),
    },
    Migration {
        version: 3,
        sql: include_str!("../migrations/0003_create_gemini_cleanup.sql"),
    },
];

pub fn initialize(app: &AppHandle) -> Result<HistoryDatabase, String> {
    let path = resolve_database_path(app)?;

    prepare_database_path(&path)
        .map_err(|error| format!("failed to prepare the private history database: {error}"))?;

    let mut connection = Connection::open(&path).map_err(|error| {
        format!(
            "failed to open history database at {}: {error}",
            path.display()
        )
    })?;

    apply_migrations(&mut connection)?;

    Ok(HistoryDatabase { path })
}

fn resolve_database_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|directory| directory.join("history.sqlite3"))
        .map_err(|error| format!("failed to resolve app data directory: {error}"))
}

fn prepare_database_path(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing app data directory"))?;
    let mut directory = fs::DirBuilder::new();
    directory.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        directory.mode(0o700);
    }
    directory.create(parent)?;
    if !parent.symlink_metadata()?.is_dir() {
        return Err(io::Error::other(
            "App data directory must be a real directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = path.symlink_metadata()?;
            if !metadata.is_file() {
                return Err(io::Error::other("History database must be a real file"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::{MetadataExt, PermissionsExt};
                if metadata.nlink() != 1 {
                    return Err(io::Error::other(
                        "History database must not have hard links",
                    ));
                }
                fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
            }
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn apply_migrations(connection: &mut Connection) -> Result<(), String> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| format!("failed to start history database migration: {error}"))?;
    let current_version = transaction
        .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
        .map_err(|error| format!("failed to read history database schema version: {error}"))?;

    for migration in MIGRATIONS
        .iter()
        .filter(|migration| migration.version > current_version)
    {
        transaction.execute_batch(migration.sql).map_err(|error| {
            format!(
                "failed to apply history database migration {}: {error}",
                migration.version
            )
        })?;
        transaction
            .pragma_update(None, "user_version", migration.version)
            .map_err(|error| {
                format!(
                    "failed to set history database schema version {}: {error}",
                    migration.version
                )
            })?;
    }

    transaction
        .commit()
        .map_err(|error| format!("failed to commit history database migration: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_previous_history_schema_without_losing_existing_rows() {
        let mut connection = Connection::open_in_memory().unwrap();
        for migration in MIGRATIONS.iter().take(2) {
            connection.execute_batch(migration.sql).unwrap();
        }
        connection.execute(
            "INSERT INTO transcriptions (id, text, provider, created_at) VALUES ('test', 'retained', 'gemini', '2026-01-01')",
            [],
        ).unwrap();
        connection.pragma_update(None, "user_version", 2).unwrap();

        apply_migrations(&mut connection).unwrap();
        apply_migrations(&mut connection).unwrap();

        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT text FROM transcriptions WHERE id = 'test'",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "retained"
        );
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM gemini_pending_cleanup", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[cfg(unix)]
    #[test]
    fn history_database_restricts_access_and_rejects_symlinks() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let parent =
            std::env::temp_dir().join(format!("speakex-db-privacy-{}", std::process::id()));
        let database = parent.join("history.sqlite3");
        prepare_database_path(&database).unwrap();
        assert_eq!(
            fs::metadata(&parent).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&database).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let link = parent.join("elsewhere.sqlite3");
        symlink(&database, &link).unwrap();
        assert!(prepare_database_path(&link).is_err());
        fs::remove_dir_all(parent).unwrap();
    }
}
