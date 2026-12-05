use super::{RecordingTranscriptionSettings, RunCompletedRecordingTranscriptionResult};
use crate::app_settings::save_history_if_enabled;
use crate::history_repository::{HistoryRepository, NewHistoryTranscription};
use crate::recording_files::{open_recording, remove_recording, retain_recording};
use crate::transcription::TranscriptionOutcome;
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings as InputSettings,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{AppHandle, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;

#[derive(Clone)]
pub(super) struct LocalEffects {
    history_repository: Arc<dyn HistorySink>,
    clipboard_writer: Arc<dyn ClipboardSink>,
    input_paster: Arc<dyn InputPasteSink>,
    clipboard_operation: Arc<tauri::async_runtime::Mutex<()>>,
    file_system: Arc<dyn FileSystem>,
}

impl LocalEffects {
    pub(super) fn new<R: Runtime>(
        history_repository: HistoryRepository,
        app: AppHandle<R>,
    ) -> Self {
        Self {
            history_repository: Arc::new(AppHistorySink {
                repository: history_repository,
                app: app.clone(),
            }),
            clipboard_writer: Arc::new(AppClipboardSink::new(app.clone())),
            input_paster: Arc::new(ActiveInputPaster { app }),
            clipboard_operation: Default::default(),
            file_system: Arc::new(StdFileSystem),
        }
    }

    #[cfg(test)]
    pub(super) fn with_dependencies(
        history_repository: Arc<dyn HistorySink>,
        clipboard_writer: Arc<dyn ClipboardSink>,
        input_paster: Arc<dyn InputPasteSink>,
        file_system: Arc<dyn FileSystem>,
    ) -> Self {
        Self {
            history_repository,
            clipboard_writer,
            input_paster,
            clipboard_operation: Default::default(),
            file_system,
        }
    }

    pub(super) fn is_file(&self, path: &Path) -> bool {
        self.file_system.is_file(path)
    }

    pub(super) async fn apply_outcome(
        &self,
        history_id: &str,
        audio_path: &Path,
        settings: &RecordingTranscriptionSettings,
        outcome: TranscriptionOutcome,
    ) -> RunCompletedRecordingTranscriptionResult {
        let transcript = outcome.transcript;
        let should_copy = settings.auto_copy || settings.paste_after_transcription;
        let operation = self.clipboard_operation.lock().await;
        let clipboard_error = if should_copy {
            self.clipboard_writer.write_text(&transcript.text).err()
        } else {
            None
        };
        let copied_to_clipboard = should_copy && clipboard_error.is_none();
        let (pasted_to_active_input, paste_error) =
            if settings.paste_after_transcription && copied_to_clipboard {
                match self.input_paster.paste_current_clipboard().await {
                    Ok(pasted) => (pasted, None),
                    Err(error) => (false, Some(error)),
                }
            } else {
                (false, None)
            };
        drop(operation);

        let mut result = RunCompletedRecordingTranscriptionResult {
            transcript,
            remote_cleanup_error: outcome.remote_cleanup_error,
            history_id: None,
            history_saved: false,
            history_error: None,
            copied_to_clipboard,
            clipboard_error,
            pasted_to_active_input,
            paste_error,
            audio_deleted: false,
            audio_delete_error: None,
            retained_audio_path: Some(audio_path.to_path_buf()),
        };
        self.finish_local_steps(history_id, audio_path, settings, &mut result);
        result
    }

    pub(super) fn finish_local_steps(
        &self,
        history_id: &str,
        pending_path: &Path,
        settings: &RecordingTranscriptionSettings,
        result: &mut RunCompletedRecordingTranscriptionResult,
    ) {
        result.history_error = None;
        result.audio_delete_error = None;

        if settings.save_audio_files && result.retained_audio_path.as_deref() == Some(pending_path)
        {
            match self.file_system.retain_file(pending_path) {
                Ok(path) => result.retained_audio_path = Some(path),
                Err(error) => result.audio_delete_error = Some(error),
            }
        }

        if !result.history_saved {
            // Pending audio remains recoverable until the database has the transcript.
            let stored_path = result
                .retained_audio_path
                .as_deref()
                .filter(|_| settings.save_audio_files && result.audio_delete_error.is_none());
            match self.save_history_entry(history_id, result, stored_path) {
                Ok(true) => {
                    result.history_id = Some(history_id.into());
                    result.history_saved = true;
                }
                Ok(false) => {}
                Err(error) => {
                    result.history_error =
                        Some(format!("failed to save transcription history: {error}"));
                    return;
                }
            }
        }

        if !settings.save_audio_files && !result.audio_deleted {
            match self.file_system.remove_file(pending_path) {
                Ok(()) => {
                    result.audio_deleted = true;
                    result.retained_audio_path = None;
                }
                Err(error) => result.audio_delete_error = Some(error),
            }
        }

        if result.history_saved {
            let error = join_outcome_errors(&[
                result.clipboard_error.as_deref(),
                result.paste_error.as_deref(),
                result.audio_delete_error.as_deref(),
                result.remote_cleanup_error.as_deref(),
            ]);
            let path = result
                .retained_audio_path
                .as_ref()
                .and_then(|path| path.to_str());
            if let Err(error) = self.history_repository.update_audio(
                history_id,
                path,
                result.audio_deleted,
                error.as_deref(),
            ) {
                result.history_error =
                    Some(format!("failed to update history audio status: {error}"));
            }
        }
    }

    fn save_history_entry(
        &self,
        id: &str,
        result: &RunCompletedRecordingTranscriptionResult,
        stored_path: Option<&Path>,
    ) -> Result<bool, String> {
        self.history_repository
            .save_transcription(&NewHistoryTranscription {
                id: id.into(),
                text: result.transcript.text.clone(),
                provider: result.transcript.provider.clone(),
                model: result.transcript.model.clone(),
                language: result.transcript.language.clone(),
                duration_ms: normalize_duration_ms(result.transcript.duration_ms)?,
                audio_path: stored_path.map(|path| path.display().to_string()),
                audio_deleted: false,
                copied_to_clipboard: result.copied_to_clipboard,
                error: join_outcome_errors(&[
                    result.clipboard_error.as_deref(),
                    result.paste_error.as_deref(),
                    result.audio_delete_error.as_deref(),
                    result.remote_cleanup_error.as_deref(),
                ]),
            })
    }
}

pub(super) trait HistorySink: Send + Sync {
    fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<bool, String>;
    fn update_audio(
        &self,
        id: &str,
        path: Option<&str>,
        deleted: bool,
        error: Option<&str>,
    ) -> Result<(), String>;
}

struct AppHistorySink<R: Runtime> {
    repository: HistoryRepository,
    app: AppHandle<R>,
}

impl<R: Runtime> HistorySink for AppHistorySink<R> {
    fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<bool, String> {
        save_history_if_enabled(&self.app, || self.repository.save_transcription(entry))
    }

    fn update_audio(
        &self,
        id: &str,
        path: Option<&str>,
        deleted: bool,
        error: Option<&str>,
    ) -> Result<(), String> {
        self.repository
            .update_transcription_audio(id, path, deleted, error)
    }
}

pub(super) trait ClipboardSink: Send + Sync {
    fn write_text(&self, text: &str) -> Result<(), String>;
}

#[async_trait::async_trait]
pub(super) trait InputPasteSink: Send + Sync {
    async fn paste_current_clipboard(&self) -> Result<bool, String>;
}

struct AppClipboardSink<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> AppClipboardSink<R> {
    fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }
}

impl<R: Runtime> ClipboardSink for AppClipboardSink<R> {
    fn write_text(&self, text: &str) -> Result<(), String> {
        write_transcript_to_clipboard(&self.app, text.to_owned())
    }
}

pub(crate) fn write_transcript_to_clipboard<R: Runtime>(
    app: &AppHandle<R>,
    text: String,
) -> Result<(), String> {
    app.clipboard()
        .write_text(text)
        .map_err(|error| format!("failed to copy transcript to the system clipboard: {error}"))
}

struct ActiveInputPaster<R: Runtime> {
    app: AppHandle<R>,
}

#[async_trait::async_trait]
impl<R: Runtime> InputPasteSink for ActiveInputPaster<R> {
    async fn paste_current_clipboard(&self) -> Result<bool, String> {
        #[cfg(target_os = "linux")]
        if crate::shortcut::uses_wayland_portal() {
            return Ok(false);
        }
        if !crate::app_settings::auto_paste_enabled(&self.app)?
            || !crate::notifications::is_main_window_inactive(&self.app)?
        {
            return Ok(false);
        }
        let mut enigo = Enigo::new(&InputSettings::default())
            .map_err(|error| format!("failed to start keyboard automation: {error}"))?;

        enigo
            .key(paste_modifier_key(), Press)
            .map_err(|error| format!("failed to press the paste modifier key: {error}"))?;
        enigo
            .key(Key::Unicode('v'), Click)
            .map_err(|error| format!("failed to press the paste key: {error}"))?;
        enigo
            .key(paste_modifier_key(), Release)
            .map_err(|error| format!("failed to release the paste modifier key: {error}"))?;

        Ok(true)
    }
}

pub(super) trait FileSystem: Send + Sync {
    fn is_file(&self, path: &Path) -> bool;
    fn remove_file(&self, path: &Path) -> Result<(), String>;
    fn retain_file(&self, path: &Path) -> Result<PathBuf, String>;
}

struct StdFileSystem;

impl FileSystem for StdFileSystem {
    fn is_file(&self, path: &Path) -> bool {
        open_recording(path).is_ok()
    }

    fn remove_file(&self, path: &Path) -> Result<(), String> {
        remove_recording(path).map_err(|error| format!("failed to delete local audio: {error}"))
    }

    fn retain_file(&self, path: &Path) -> Result<PathBuf, String> {
        retain_recording(path).map_err(|error| format!("failed to retain local audio: {error}"))
    }
}

fn normalize_duration_ms(duration_ms: Option<u64>) -> Result<Option<i64>, String> {
    duration_ms
        .map(|value| {
            i64::try_from(value).map_err(|_| {
                format!("transcription duration {value}ms exceeds supported history range")
            })
        })
        .transpose()
}

fn join_outcome_errors(values: &[Option<&str>]) -> Option<String> {
    let errors = values
        .iter()
        .flatten()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();

    (!errors.is_empty()).then(|| errors.join("; "))
}

#[cfg(target_os = "macos")]
fn paste_modifier_key() -> Key {
    Key::Meta
}

#[cfg(not(target_os = "macos"))]
fn paste_modifier_key() -> Key {
    Key::Control
}
