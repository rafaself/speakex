use crate::transcription::TranscriptionModel;
use reqwest::blocking::Client;
use reqwest::redirect::Policy;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const DEFAULT_WHISPER_MODEL: &str = "base-q5_1";
const MODEL_DIRECTORY: &str = "whisper-models";
const MODEL_SOURCE: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";
const STALE_DOWNLOAD_AGE: Duration = Duration::from_secs(24 * 60 * 60);

struct ModelArtifact {
    model: TranscriptionModel,
    filename: &'static str,
    size: u64,
    sha256: &'static str,
}

const TINY: ModelArtifact = ModelArtifact {
    model: TranscriptionModel {
        id: "tiny-q5_1",
        label: "Whisper Tiny",
        download_size_bytes: Some(32_152_673),
    },
    filename: "ggml-tiny-q5_1.bin",
    size: 32_152_673,
    sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
};
const BASE: ModelArtifact = ModelArtifact {
    model: TranscriptionModel {
        id: DEFAULT_WHISPER_MODEL,
        label: "Whisper Base",
        download_size_bytes: Some(59_707_625),
    },
    filename: "ggml-base-q5_1.bin",
    size: 59_707_625,
    sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
};

pub(crate) const WHISPER_MODELS: &[TranscriptionModel] = &[TINY.model, BASE.model];

fn artifact(id: &str) -> Result<&'static ModelArtifact, String> {
    [&TINY, &BASE]
        .into_iter()
        .find(|artifact| artifact.model.id == id)
        .ok_or_else(|| "Unsupported Local Whisper model.".into())
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelDownloadProgress {
    downloaded_bytes: u64,
    total_bytes: u64,
}

#[derive(Clone)]
pub(crate) struct WhisperModels {
    app_data: PathBuf,
    download: Arc<Mutex<()>>,
}

impl WhisperModels {
    pub(crate) fn new(app_data: PathBuf) -> Self {
        Self {
            app_data,
            download: Arc::new(Mutex::new(())),
        }
    }

    pub(crate) fn installed(&self, id: &str) -> Result<bool, String> {
        let artifact = artifact(id)?;
        let Some(directory) = self.directory(false)? else {
            return Ok(false);
        };
        installed(&directory, artifact)
    }

    pub(crate) fn load_verified(&self, id: &str) -> Result<Vec<u8>, String> {
        let artifact = artifact(id)?;
        let missing = || {
            format!(
                "Install {} in Settings to transcribe this recording.",
                artifact.model.label
            )
        };
        let directory = self.directory(false)?.ok_or_else(missing)?;
        let file = open_model(&directory, artifact)?.ok_or_else(missing)?;
        let mut bytes = Vec::with_capacity(artifact.size as usize);
        if copy_and_verify(file, &mut bytes, artifact, |_| {})? {
            Ok(bytes)
        } else {
            Err(missing())
        }
    }

    pub(crate) fn install(
        &self,
        id: &str,
        report: impl FnMut(ModelDownloadProgress),
    ) -> Result<(), String> {
        let artifact = artifact(id)?;
        let _download = self
            .download
            .try_lock()
            .map_err(|_| "A Whisper model download is already in progress.")?;
        let directory = self
            .directory(true)?
            .ok_or("SpeakEx could not create the Whisper model folder.")?;
        if installed(&directory, artifact)? {
            return Ok(());
        }
        purge_stale_downloads(&directory);

        let client = Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(10 * 60))
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() >= 4 || !is_model_host(attempt.url()) {
                    attempt.error("unexpected Whisper model redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|_| "SpeakEx could not start the Whisper model download.")?;
        let response = client
            .get(format!(
                "{MODEL_SOURCE}/{}?download=true",
                artifact.filename
            ))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|_| "The Whisper model download failed. Check your connection and retry.")?;
        if response
            .content_length()
            .is_some_and(|size| size != artifact.size)
        {
            return Err("The Whisper model download had an unexpected size.".into());
        }
        install_file(&directory, artifact, response, report)
    }

    fn directory(&self, create: bool) -> Result<Option<PathBuf>, String> {
        let app_data = self
            .app_data
            .canonicalize()
            .map_err(|_| "SpeakEx could not open its application data folder.")?;
        let path = app_data.join(MODEL_DIRECTORY);
        if create {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("SpeakEx could not create the Whisper model folder.".into()),
            }
        }
        match fs::symlink_metadata(&path) {
            Ok(metadata)
                if metadata.is_dir() && path.canonicalize().ok().as_ref() == Some(&path) =>
            {
                Ok(Some(path))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(None),
            _ => Err("The Whisper model folder is not available.".into()),
        }
    }
}

fn is_model_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            matches!(
                host,
                "huggingface.co"
                    | "cas-bridge.xethub.hf.co"
                    | "cdn-lfs.huggingface.co"
                    | "cdn-lfs-us-1.hf.co"
            ) || host.ends_with(".aws.cdn.hf.co")
        })
}

fn installed(directory: &Path, artifact: &ModelArtifact) -> Result<bool, String> {
    let Some(file) = open_model(directory, artifact)? else {
        return Ok(false);
    };
    copy_and_verify(file, io::sink(), artifact, |_| {})
}

fn open_model(directory: &Path, artifact: &ModelArtifact) -> Result<Option<File>, String> {
    let path = directory.join(artifact.filename);
    let inspect_error = "SpeakEx could not read the installed Whisper model.";
    let expected = match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && metadata.len() == artifact.size => metadata,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(inspect_error.into()),
    };
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(&path).map_err(|_| inspect_error)?;
    let actual = file.metadata().map_err(|_| inspect_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if actual.dev() != expected.dev() || actual.ino() != expected.ino() || actual.nlink() != 1 {
            return Ok(None);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if actual.file_attributes() & 0x400 != 0 {
            return Ok(None);
        }
    }
    Ok((actual.is_file() && actual.len() == expected.len()).then_some(file))
}

fn install_file(
    directory: &Path,
    artifact: &ModelArtifact,
    input: impl Read,
    report: impl FnMut(ModelDownloadProgress),
) -> Result<(), String> {
    static NEXT_DOWNLOAD: AtomicU64 = AtomicU64::new(0);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let file_name = format!(
        ".{}-{}-{nonce}-{}.part",
        artifact.filename,
        std::process::id(),
        NEXT_DOWNLOAD.fetch_add(1, Ordering::Relaxed)
    );
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let path = directory.join(file_name);
    let file = options
        .open(&path)
        .map_err(|_| "SpeakEx could not create a temporary model file.")?;
    let mut staged = StagedDownload(Some(path));
    {
        let mut file = file;
        if !copy_and_verify(input, &mut file, artifact, report)? {
            return Err("The Whisper model failed verification. Try the download again.".into());
        }
        file.sync_all()
            .map_err(|_| "SpeakEx could not save the Whisper model.")?;
    }

    if directory.canonicalize().ok().as_deref() != Some(directory) {
        return Err("The Whisper model folder has changed.".into());
    }
    fs::rename(
        staged.0.as_ref().unwrap(),
        directory.join(artifact.filename),
    )
    .map_err(|_| "SpeakEx could not install the verified Whisper model.")?;
    staged.0 = None;
    Ok(())
}

struct StagedDownload(Option<PathBuf>);

impl Drop for StagedDownload {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn purge_stale_downloads(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".ggml-")
            && name.ends_with(".part")
            && entry.metadata().is_ok_and(|metadata| {
                metadata.is_file()
                    && metadata
                        .modified()
                        .ok()
                        .and_then(|time| time.elapsed().ok())
                        .is_some_and(|age| age >= STALE_DOWNLOAD_AGE)
            })
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn copy_and_verify(
    mut input: impl Read,
    mut output: impl Write,
    artifact: &ModelArtifact,
    mut report: impl FnMut(ModelDownloadProgress),
) -> Result<bool, String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0;
    let mut reported = 0;
    loop {
        let bytes = match input.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result.map_err(|_| "SpeakEx could not read the complete Whisper model.")?,
        };
        if bytes == 0 {
            break;
        }
        total += bytes as u64;
        if total > artifact.size {
            return Ok(false);
        }
        output
            .write_all(&buffer[..bytes])
            .map_err(|_| "SpeakEx could not write the Whisper model.")?;
        hasher.update(&buffer[..bytes]);
        if total == artifact.size || total - reported >= 512 * 1024 {
            report(ModelDownloadProgress {
                downloaded_bytes: total,
                total_bytes: artifact.size,
            });
            reported = total;
        }
    }
    Ok(total == artifact.size && format!("{:x}", hasher.finalize()) == artifact.sha256)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: ModelArtifact = ModelArtifact {
        model: TINY.model,
        filename: "ggml-test.bin",
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            static NEXT_TEST: AtomicU64 = AtomicU64::new(0);
            let count = NEXT_TEST.fetch_add(1, Ordering::Relaxed);
            let instant = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "speakex-whisper-models-{}-{instant}-{count}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_complete_verified_bytes_are_published_and_progress_precedes_publish() {
        let dir = TestDirectory::new();
        let output = dir.0.join(EXAMPLE.filename);

        for input in [b"ab".as_slice(), b"xyz", b"abcd"] {
            let result = install_file(&dir.0, &EXAMPLE, input, |_| {});
            assert!(result.unwrap_err().contains("failed verification"));
            assert!(!output.exists());
            assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
        }

        let mut reports = Vec::new();
        install_file(&dir.0, &EXAMPLE, b"abc".as_slice(), |progress| {
            assert!(!output.exists());
            reports.push((progress.downloaded_bytes, progress.total_bytes));
        })
        .unwrap();
        assert_eq!(reports, [(3, 3)]);
        assert!(installed(&dir.0, &EXAMPLE).unwrap());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn read_errors_preserve_previous_model_and_remove_staging_file() {
        let dir = TestDirectory::new();
        let output = dir.0.join(EXAMPLE.filename);
        fs::write(&output, b"abc").unwrap();

        #[derive(Default)]
        struct BrokenDownload(bool);
        impl Read for BrokenDownload {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                if self.0 {
                    return Err(io::ErrorKind::ConnectionReset.into());
                }
                self.0 = true;
                bytes[..2].copy_from_slice(b"ab");
                Ok(2)
            }
        }

        assert!(install_file(&dir.0, &EXAMPLE, BrokenDownload::default(), |_| {}).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"abc");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn readiness_rejects_same_size_corruption_and_install_can_replace_it() {
        let dir = TestDirectory::new();
        fs::write(dir.0.join(EXAMPLE.filename), b"xbc").unwrap();
        assert!(!installed(&dir.0, &EXAMPLE).unwrap());
        install_file(&dir.0, &EXAMPLE, b"abc".as_slice(), |_| {}).unwrap();
        assert!(installed(&dir.0, &EXAMPLE).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn readiness_rejects_linked_model_files_and_folders() {
        let dir = TestDirectory::new();
        let external = TestDirectory::new();
        let source = external.0.join(EXAMPLE.filename);
        fs::write(&source, b"abc").unwrap();
        std::os::unix::fs::symlink(&source, dir.0.join(EXAMPLE.filename)).unwrap();
        assert!(!installed(&dir.0, &EXAMPLE).unwrap());
        std::os::unix::fs::symlink(&external.0, dir.0.join(MODEL_DIRECTORY)).unwrap();
        let storage = WhisperModels::new(dir.0.clone());
        assert!(storage.installed(TINY.model.id).is_err());
        assert!(!source.with_file_name(TINY.filename).exists());
    }

    #[test]
    #[ignore = "downloads public Whisper model weights"]
    fn downloads_and_verifies_the_pinned_base_artifact() {
        let dir = TestDirectory::new();
        let storage = WhisperModels::new(dir.0.clone());
        assert!(!storage.installed(DEFAULT_WHISPER_MODEL).unwrap());
        storage.install(DEFAULT_WHISPER_MODEL, |_| {}).unwrap();
        assert!(storage.installed(DEFAULT_WHISPER_MODEL).unwrap());
        assert_eq!(
            storage.load_verified(DEFAULT_WHISPER_MODEL).unwrap().len(),
            BASE.size as usize
        );
    }

    #[test]
    fn catalog_and_redirect_rules_reject_untrusted_download_targets() {
        assert!(artifact("../ggml-base-q5_1.bin").is_err());
        for url in [
            "http://huggingface.co/anything",
            "https://huggingface.co.example.org/anything",
            "https://huggingface.co:8443/anything",
            "https://user@huggingface.co/anything",
            "https://us.aws.cdn.hf.co.example.org/anything",
        ] {
            assert!(!is_model_host(&url.parse().unwrap()));
        }
        assert!(is_model_host(&MODEL_SOURCE.parse().unwrap()));
        assert!(is_model_host(
            &"https://us.aws.cdn.hf.co/anything".parse().unwrap()
        ));
        assert!(is_model_host(
            &"https://cas-bridge.xethub.hf.co/anything".parse().unwrap()
        ));
    }
}
