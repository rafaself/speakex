use crate::history_database::HistoryDatabase;
use crate::history_repository::{
    ClearErrorLogsResult, ClearHistoryResult, DeleteTranscriptionResult, ErrorLogEntry,
    HistoryRepository, HistoryTranscription, HistoryTranscriptionSummary, NewErrorLog,
};
use crate::recording_files::open_recording;
use crate::tray::MAIN_WINDOW_LABEL;
use serde::Deserialize;
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use tauri::{
    async_runtime::{self, Mutex},
    ipc::Response,
    Manager, Url, WebviewWindow,
};

pub(crate) struct HistoryAudio {
    pending_dir: PathBuf,
    loading: Mutex<()>,
}

const HISTORY_AUDIO_CHUNK_BYTES: u64 = 1024 * 1024;

impl HistoryAudio {
    pub(crate) fn new(pending_dir: PathBuf) -> Self {
        Self {
            pending_dir,
            loading: Mutex::default(),
        }
    }
}

#[tauri::command]
pub fn get_history(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Vec<HistoryTranscriptionSummary>, String> {
    HistoryRepository::new(history_database.inner().clone()).get_history()
}

#[tauri::command]
pub fn get_transcription(
    id: String,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Option<HistoryTranscription>, String> {
    validate_history_id(&id)?;
    HistoryRepository::new(history_database.inner().clone()).get_transcription(&id)
}

#[tauri::command]
pub(crate) async fn get_history_audio(
    id: String,
    offset: u64,
    window: WebviewWindow,
    history_database: tauri::State<'_, HistoryDatabase>,
    audio: tauri::State<'_, HistoryAudio>,
) -> Result<Response, String> {
    if window.label() != MAIN_WINDOW_LABEL || !can_access_history_audio(&window) {
        return Err("Recorded audio is only available in the SpeakeX window.".into());
    }
    validate_history_id(&id)?;
    let database = history_database.inner().clone();
    let pending_dir = audio.pending_dir.clone();
    let _loading = audio
        .loading
        .try_lock()
        .map_err(|_| "Another recording is already loading.")?;
    let bytes = async_runtime::spawn_blocking(move || {
        read_history_audio(&HistoryRepository::new(database), &pending_dir, &id, offset)
    })
    .await
    .map_err(|_| "The recording could not be loaded.")??;

    Ok(Response::new(bytes))
}

fn can_access_history_audio(window: &WebviewWindow) -> bool {
    let Ok(url) = window.url() else {
        return false;
    };
    let dev_url = window.app_handle().config().build.dev_url.as_ref();

    is_local_history_url(&url, dev_url.filter(|_| tauri::is_dev()))
}

fn is_local_history_url(url: &Url, dev_url: Option<&Url>) -> bool {
    let bundled_url = if cfg!(any(windows, target_os = "android")) {
        matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost")
    } else {
        url.scheme() == "tauri" && url.host_str() == Some("localhost")
    };
    (bundled_url && url.port().is_none())
        || dev_url.is_some_and(|dev_url| dev_url.origin() == url.origin())
}

fn read_history_audio(
    repository: &HistoryRepository,
    pending_dir: &Path,
    id: &str,
    offset: u64,
) -> Result<Vec<u8>, String> {
    const UNAVAILABLE: &str = "The recording audio is no longer available.";
    let entry = repository
        .get_transcription(id)
        .map_err(|_| "The recording could not be loaded.")?
        .ok_or(UNAVAILABLE)?;
    let path = Path::new(entry.audio_path.as_deref().ok_or(UNAVAILABLE)?);
    if entry.audio_deleted
        || !path
            .parent()
            .is_some_and(|parent| parent == pending_dir || Some(parent) == pending_dir.parent())
    {
        return Err(UNAVAILABLE.into());
    }
    let (mut file, size) = open_recording(path).map_err(|_| UNAVAILABLE)?;
    let remaining = size
        .checked_sub(offset)
        .ok_or("The recording offset is outside the audio file.")?;
    let mut bytes = vec![0; remaining.min(HISTORY_AUDIO_CHUNK_BYTES) as usize];
    file.seek(SeekFrom::Start(offset))
        .map_err(|_| UNAVAILABLE)?;
    file.read_exact(&mut bytes).map_err(|_| UNAVAILABLE)?;
    Ok(bytes)
}

#[tauri::command]
pub fn delete_transcription(
    id: String,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<DeleteTranscriptionResult, String> {
    validate_history_id(&id)?;
    HistoryRepository::new(history_database.inner().clone()).delete_transcription(&id)
}

#[tauri::command]
pub fn clear_history(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<ClearHistoryResult, String> {
    HistoryRepository::new(history_database.inner().clone()).clear_history()
}

fn validate_history_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
        return Err("Invalid history identifier.".into());
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateErrorLogRequest {
    scope: String,
    source: String,
    summary: String,
    detail: String,
}

#[tauri::command]
pub fn get_error_logs(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Vec<ErrorLogEntry>, String> {
    HistoryRepository::new(history_database.inner().clone()).get_error_logs()
}

#[tauri::command]
pub fn clear_error_logs(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<ClearErrorLogsResult, String> {
    HistoryRepository::new(history_database.inner().clone()).clear_error_logs()
}

#[tauri::command]
pub fn create_error_log(
    request: CreateErrorLogRequest,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<(), String> {
    request.validate()?;
    HistoryRepository::new(history_database.inner().clone()).save_error_log(&NewErrorLog {
        scope: request.scope,
        source: request.source,
        summary: request.summary,
        detail: request.detail,
    })
}

impl CreateErrorLogRequest {
    fn validate(&self) -> Result<(), String> {
        if self.source != "frontend"
            || !matches!(
                self.scope.as_str(),
                "recording" | "transcription" | "settings" | "history"
            )
            || self.summary.trim().is_empty()
            || self.summary.len() > 256
            || self.detail.trim().is_empty()
            || self.detail.len() > 8_192
        {
            return Err("Invalid error log entry.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history_database::initialize_schema,
        history_repository::NewHistoryTranscription,
        recording_files::{prepare_recording_directory, write_wav_header},
    };
    use rusqlite::Connection;
    use std::{
        fs::{self, File},
        io::Write,
    };

    #[test]
    fn history_audio_accepts_only_bundled_and_configured_development_urls() {
        let bundled = if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost/"
        } else {
            "tauri://localhost/"
        };
        let dev = Url::parse("http://localhost:1420/").unwrap();
        assert!(is_local_history_url(&Url::parse(bundled).unwrap(), None));
        assert!(is_local_history_url(
            &dev.join("history").unwrap(),
            Some(&dev)
        ));
        assert!(!is_local_history_url(&dev, None));
        assert!(!is_local_history_url(
            &Url::parse("http://localhost:1421/").unwrap(),
            Some(&dev)
        ));
        assert!(!is_local_history_url(
            &Url::parse("https://example.com/").unwrap(),
            Some(&dev)
        ));
    }

    #[test]
    fn history_audio_reads_bounded_chunks_from_recorded_paths_only() {
        let root =
            std::env::temp_dir().join(format!("speakex-history-audio-{}", std::process::id()));
        let pending = prepare_recording_directory(&root.join("recordings")).unwrap();
        let root = pending.parent().unwrap().parent().unwrap();
        let database_path = root.join("history.sqlite3");
        initialize_schema(&mut Connection::open(&database_path).unwrap()).unwrap();
        let repository = HistoryRepository::new(HistoryDatabase::from_path(database_path));
        let retained = root.join("recordings/recording-retained.wav");
        let recoverable = pending.join("recording-recoverable.wav");
        let outside = root.join("outside.wav");
        let size = HISTORY_AUDIO_CHUNK_BYTES as u32 + 2;

        let mut wav = Vec::new();
        write_wav_header(&mut wav, 16_000, 1, size).unwrap();
        wav.resize(wav.len() + size as usize, 24);
        for path in [&retained, &recoverable, &outside] {
            File::create(path).unwrap().write_all(&wav).unwrap();
        }
        for (id, path, deleted) in [
            ("retained", &retained, false),
            ("recoverable", &recoverable, false),
            ("outside", &outside, false),
            ("deleted", &retained, true),
        ] {
            repository
                .save_transcription(&NewHistoryTranscription {
                    id: id.into(),
                    text: "Fixture transcript".into(),
                    provider: "local-whisper".into(),
                    model: None,
                    language: None,
                    duration_ms: None,
                    audio_path: Some(path.to_str().unwrap().into()),
                    audio_deleted: deleted,
                    copied_to_clipboard: false,
                    error: None,
                })
                .unwrap();
        }

        let first = read_history_audio(&repository, &pending, "retained", 0).unwrap();
        assert_eq!(first, wav[..HISTORY_AUDIO_CHUNK_BYTES as usize]);
        let rest = read_history_audio(&repository, &pending, "retained", HISTORY_AUDIO_CHUNK_BYTES)
            .unwrap();
        assert_eq!(rest, wav[HISTORY_AUDIO_CHUNK_BYTES as usize..]);
        let eof = wav.len() as u64;
        assert!(read_history_audio(&repository, &pending, "retained", eof)
            .unwrap()
            .is_empty());
        assert!(read_history_audio(&repository, &pending, "retained", eof + 1).is_err());
        assert!(read_history_audio(&repository, &pending, "recoverable", 0).is_ok());
        for id in ["outside", "deleted", "missing"] {
            assert!(read_history_audio(&repository, &pending, id, 0).is_err());
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bounds_frontend_log_payloads_and_rejects_other_sources() {
        let mut entry = CreateErrorLogRequest {
            source: "frontend".into(),
            scope: "recording".into(),
            summary: "Recording failed".into(),
            detail: "Audio source disconnected".into(),
        };
        assert!(entry.validate().is_ok());
        entry.source = "backend".into();
        assert!(entry.validate().is_err());
        entry.source = "frontend".into();
        entry.detail = "a".repeat(8_193);
        assert!(entry.validate().is_err());
        assert!(validate_history_id(&"a".repeat(129)).is_err());
    }
}
