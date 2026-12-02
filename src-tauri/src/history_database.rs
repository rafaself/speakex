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

pub fn initialize(app: &AppHandle) -> Result<HistoryDatabase, String> {
    let path = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("failed to resolve app data directory: {error}"))?
        .join("history.sqlite3");
    prepare_database_path(&path)
        .map_err(|error| format!("failed to prepare the private history database: {error}"))?;

    let mut connection = Connection::open(&path).map_err(|error| {
        format!(
            "failed to open history database at {}: {error}",
            path.display()
        )
    })?;

    initialize_schema(&mut connection)?;

    Ok(HistoryDatabase { path })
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

pub(crate) fn initialize_schema(connection: &mut Connection) -> Result<(), String> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| format!("failed to start history database initialization: {error}"))?;
    transaction
        .execute_batch(include_str!("../schema.sql"))
        .map_err(|error| format!("failed to initialize history database schema: {error}"))?;
    transaction
        .commit()
        .map_err(|error| format!("failed to commit history database initialization: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_the_current_schema_without_replacing_existing_rows() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize_schema(&mut connection).unwrap();
        connection
            .execute(
                "INSERT INTO transcriptions (id, text, provider, created_at) VALUES ('test', 'retained', 'gemini', '2026-01-01')",
                [],
            )
            .unwrap();

        initialize_schema(&mut connection).unwrap();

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
