use crate::app_data::prepare_private_directory;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
};

pub(crate) struct SingleInstance {
    _lock: File,
    activation_request: PathBuf,
}

impl SingleInstance {
    pub(crate) fn claim(app_data: &Path) -> io::Result<Option<Self>> {
        prepare_private_directory(app_data)?;
        let lock_path = app_data.join("instance.lock");
        match lock_path.symlink_metadata() {
            Ok(metadata) if !metadata.is_file() => {
                return Err(io::Error::other("Instance lock must be a real file"));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }

        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(lock_path)?;
        let activation_request = app_data.join("show-window.request");
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                _lock: lock,
                activation_request,
            })),
            Err(TryLockError::WouldBlock) => {
                // One pending request is enough for simultaneous launches.
                match File::create_new(activation_request) {
                    Ok(_) => Ok(None),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(None),
                    Err(error) => Err(error),
                }
            }
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    pub(crate) fn take_activation_request(&self) -> bool {
        fs::remove_file(&self.activation_request).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn duplicate_launches_request_activation_and_exit_until_the_owner_drops_the_lock() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let app_data =
            std::env::temp_dir().join(format!("speakex-instance-{}-{stamp}", std::process::id()));

        let first = SingleInstance::claim(&app_data).unwrap().unwrap();
        assert!(!first.take_activation_request());
        assert!(SingleInstance::claim(&app_data).unwrap().is_none());
        assert!(SingleInstance::claim(&app_data).unwrap().is_none());
        assert!(first.take_activation_request());
        assert!(!first.take_activation_request());
        drop(first);

        let reopened = SingleInstance::claim(&app_data).unwrap().unwrap();
        assert!(!reopened.take_activation_request());
        drop(reopened);
        fs::remove_dir_all(app_data).unwrap();
    }
}
