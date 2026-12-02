use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub(crate) const MAX_AUDIO_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const WAV_HEADER_BYTES: u64 = 44;
const MAX_PENDING_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PENDING_RECORDINGS: usize = 64;
const RECOVERY_PERIOD: Duration = Duration::from_secs(24 * 60 * 60);
const PENDING_DIRECTORY: &str = "pending-v1";

pub(crate) fn prepare_recording_directory(root: &Path) -> io::Result<PathBuf> {
    create_recording_directory(root)?;
    let pending = root.join(PENDING_DIRECTORY);
    create_recording_directory(&pending)?;
    let pending = pending.canonicalize()?;
    purge_expired_recordings(&pending, SystemTime::now())?;
    Ok(pending)
}

fn create_recording_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other(
            "Recording directory must be a real directory",
        ));
    }
    Ok(())
}

fn purge_expired_recordings(pending: &Path, now: SystemTime) -> io::Result<(usize, u64)> {
    let mut count = 0;
    let mut bytes: u64 = 0;
    for entry in fs::read_dir(pending)? {
        let entry = entry?;
        if entry
            .path()
            .extension()
            .is_none_or(|extension| extension != "wav")
            || !entry
                .file_name()
                .to_string_lossy()
                .starts_with("recording-")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if now
            .duration_since(metadata.modified()?)
            .is_ok_and(|age| age >= RECOVERY_PERIOD)
        {
            match fs::remove_file(entry.path()) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        } else {
            count += 1;
            bytes = bytes.saturating_add(metadata.len());
        }
    }
    Ok((count, bytes))
}

pub(crate) fn check_pending_capacity(path: &Path) -> io::Result<()> {
    if !path.ends_with(PENDING_DIRECTORY) {
        return Err(io::Error::other("Invalid pending recording directory"));
    }
    verify_recording_directory(path)?;
    let (count, bytes) = purge_expired_recordings(path, SystemTime::now())?;
    if count >= MAX_PENDING_RECORDINGS || bytes > MAX_PENDING_BYTES - MAX_AUDIO_BYTES {
        return Err(io::Error::other("Too much recoverable audio is pending. Move or remove recordings in the pending directory to record again."));
    }
    Ok(())
}

fn verify_recording_directory(path: &Path) -> io::Result<()> {
    if path.canonicalize()? == path {
        Ok(())
    } else {
        Err(io::Error::other("Recording directory has changed"))
    }
}

pub(crate) fn remove_recording(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing recording directory"))?;
    verify_recording_directory(parent)?;
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn retain_recording(path: &Path) -> io::Result<PathBuf> {
    let Some(pending) = path
        .parent()
        .filter(|parent| parent.ends_with(PENDING_DIRECTORY))
    else {
        // Switching providers can transcribe an already retained recording.
        return Ok(path.to_path_buf());
    };
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("Missing recording filename"))?;
    verify_recording_directory(pending)?;
    let destination = pending.with_file_name(name);
    fs::rename(path, &destination)?;
    Ok(destination)
}

pub(crate) fn open_recording(path: &Path) -> io::Result<(File, u64)> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid recording file");
    // Paths come from the recorder and are already canonical up to the filename.
    if path.extension().is_none_or(|extension| extension != "wav") || path.canonicalize()? != path {
        return Err(invalid());
    }
    let expected = path.symlink_metadata()?;
    if !expected.is_file() {
        return Err(invalid());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT prevents following a replaced leaf.
        options.custom_flags(0x0020_0000);
    }
    let mut file = options.open(path)?;
    let actual = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if actual.dev() != expected.dev() || actual.ino() != expected.ino() || actual.nlink() != 1 {
            return Err(invalid());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if actual.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
    }

    let size = actual.len();
    if !actual.is_file() || size <= WAV_HEADER_BYTES || size > MAX_AUDIO_BYTES {
        return Err(invalid());
    }
    let mut header = [0; WAV_HEADER_BYTES as usize];
    file.read_exact(&mut header)?;
    let riff_size = u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap()));
    let data_size = u64::from(u32::from_le_bytes(header[40..44].try_into().unwrap()));
    let channels = u16::from_le_bytes(header[22..24].try_into().unwrap());
    let block_size = u16::from_le_bytes(header[32..34].try_into().unwrap());
    if &header[0..4] != b"RIFF"
        || &header[8..16] != b"WAVEfmt "
        || header[16..22] != [16, 0, 0, 0, 1, 0]
        || channels == 0
        || channels.checked_mul(2) != Some(block_size)
        || header[34..36] != [16, 0]
        || &header[36..40] != b"data"
        || data_size % u64::from(block_size) != 0
        || riff_size + 8 != size
        || data_size + WAV_HEADER_BYTES != size
    {
        return Err(invalid());
    }
    file.rewind()?;
    Ok((file, size))
}

pub(crate) fn write_wav_header(
    file: &mut impl Write,
    sample_rate_hz: u32,
    channels: u16,
    data_bytes_written: u32,
) -> io::Result<()> {
    let byte_rate = sample_rate_hz
        .checked_mul(u32::from(channels))
        .and_then(|value| value.checked_mul(u32::from(2u16)))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid WAV byte rate"))?;
    let block_align = channels.checked_mul(2u16).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "invalid WAV block alignment")
    })?;
    let chunk_size = 36u32
        .checked_add(data_bytes_written)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid WAV chunk size"))?;

    file.write_all(b"RIFF")?;
    file.write_all(&chunk_size.to_le_bytes())?;
    file.write_all(b"WAVE")?;
    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&channels.to_le_bytes())?;
    file.write_all(&sample_rate_hz.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_bytes_written.to_le_bytes())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiration_removes_only_old_pending_audio() {
        let root = std::env::temp_dir().join(format!("speakex-expiration-{}", std::process::id()));
        let pending = prepare_recording_directory(&root).unwrap();
        let stale = pending.join("recording-old.wav");
        let recent = pending.join("recording-current.wav");
        let retained = root.join("recording-retained.wav");
        File::create(&stale)
            .unwrap()
            .set_modified(SystemTime::now() - RECOVERY_PERIOD * 2)
            .unwrap();
        File::create(&recent).unwrap();
        File::create(&retained).unwrap();

        purge_expired_recordings(&pending, SystemTime::now()).unwrap();

        assert!(!stale.exists());
        assert!(recent.exists());
        assert!(retained.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_full_pending_directory_preserves_recoverable_audio() {
        let root =
            std::env::temp_dir().join(format!("speakex-pending-capacity-{}", std::process::id()));
        let pending = prepare_recording_directory(&root).unwrap();
        for index in 0..MAX_PENDING_RECORDINGS {
            File::create(pending.join(format!("recording-{index}.wav"))).unwrap();
        }
        assert!(check_pending_capacity(&root).is_err());
        assert!(check_pending_capacity(&pending).is_err());
        assert!(pending.join("recording-0.wav").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_non_audio_and_symbolic_links() {
        let root = std::env::temp_dir().join(format!("speakex-validation-{}", std::process::id()));
        let pending = prepare_recording_directory(&root).unwrap();
        let text = pending.join("recording-text.wav");
        fs::write(&text, [b'a'; 100]).unwrap();
        assert!(open_recording(&text).is_err());

        #[cfg(unix)]
        {
            let link = pending.join("recording-link.wav");
            std::os::unix::fs::symlink(&text, &link).unwrap();
            assert!(open_recording(&link).is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
