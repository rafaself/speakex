use crate::history_repository::{HistoryRepository, NewHistoryTranscription};
use crate::recorder::CompletedRecording;
use crate::recording_files::{remove_recording, retain_recording};
use crate::transcription::{AudioInput, Transcript, TranscriptionOptions, TranscriptionService};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings as InputSettings,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{AppHandle, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualTranscriptionSettings {
    pub default_language: Option<String>,
    pub auto_copy: bool,
    pub save_audio_files: bool,
    pub save_transcription_history: bool,
    pub paste_after_transcription: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunCompletedRecordingTranscriptionResult {
    pub transcript: Transcript,
    pub remote_cleanup_error: Option<String>,
    pub history_id: Option<String>,
    pub history_saved: bool,
    pub history_error: Option<String>,
    pub copied_to_clipboard: bool,
    pub clipboard_error: Option<String>,
    pub pasted_to_active_input: bool,
    pub paste_error: Option<String>,
    pub audio_deleted: bool,
    pub audio_delete_error: Option<String>,
    pub retained_audio_path: Option<PathBuf>,
}

#[derive(Default)]
pub(crate) struct ManualTranscriptionState {
    completed: Option<RunCompletedRecordingTranscriptionResult>,
    discarded: bool,
    settings: Option<ManualTranscriptionSettings>,
}

impl ManualTranscriptionState {
    pub(crate) fn discard(&mut self) {
        self.discarded = true;
        self.completed = None;
    }

    pub(crate) fn can_retry_local_steps(&self) -> bool {
        self.completed.as_ref().is_some_and(|result| {
            result.history_error.is_some() || result.audio_delete_error.is_some()
        })
    }
}

#[derive(Clone)]
pub struct ManualTranscriptionFlow {
    transcription_service: TranscriptionService,
    history_repository: Arc<dyn HistorySink>,
    clipboard_writer: Arc<dyn ClipboardSink>,
    input_paster: Arc<dyn InputPasteSink>,
    file_system: Arc<dyn FileSystem>,
}

impl ManualTranscriptionFlow {
    pub fn new<R: Runtime>(
        transcription_service: TranscriptionService,
        history_repository: HistoryRepository,
        app: AppHandle<R>,
    ) -> Self {
        Self::with_dependencies(
            transcription_service,
            Arc::new(history_repository),
            Arc::new(AppClipboardSink::new(app)),
            Arc::new(ActiveInputPaster),
            Arc::new(StdFileSystem),
        )
    }

    fn with_dependencies(
        transcription_service: TranscriptionService,
        history_repository: Arc<dyn HistorySink>,
        clipboard_writer: Arc<dyn ClipboardSink>,
        input_paster: Arc<dyn InputPasteSink>,
        file_system: Arc<dyn FileSystem>,
    ) -> Self {
        Self {
            transcription_service,
            history_repository,
            clipboard_writer,
            input_paster,
            file_system,
        }
    }

    pub(crate) async fn run_recording(
        &self,
        completed: CompletedRecording,
        settings: ManualTranscriptionSettings,
    ) -> Result<RunCompletedRecordingTranscriptionResult, String> {
        let mut state = completed
            .transcription
            .try_lock()
            .map_err(|_| "Transcription is already running for this recording.")?;
        if state.discarded {
            return Err("The completed recording is no longer available.".into());
        }
        if let Some(mut result) = state.completed.clone() {
            if state.can_retry_local_steps() {
                self.finish_local_steps(
                    &completed.recording.session_id,
                    &completed.recording.audio_input.path,
                    state
                        .settings
                        .as_ref()
                        .expect("completed workflow has settings"),
                    &mut result,
                );
                state.completed = Some(result.clone());
            }
            return Ok(result);
        }

        let result = self
            .run(
                &completed.recording.session_id,
                completed.recording.audio_input,
                &settings,
            )
            .await?;
        state.completed = Some(result.clone());
        state.settings = Some(settings);
        Ok(result)
    }

    async fn run(
        &self,
        history_id: &str,
        audio_input: AudioInput,
        settings: &ManualTranscriptionSettings,
    ) -> Result<RunCompletedRecordingTranscriptionResult, String> {
        if !self.file_system.is_file(&audio_input.path) {
            return Err(format!(
                "The completed recording is no longer available at {}.",
                audio_input.path.display()
            ));
        }

        let outcome = self
            .transcription_service
            .transcribe(
                audio_input.clone(),
                TranscriptionOptions {
                    language: settings.default_language.clone(),
                    ..Default::default()
                },
            )
            .await
            .map_err(|error| format!("Transcription failed: {error}"))?;

        let transcript = outcome.transcript;
        let should_copy = settings.auto_copy || settings.paste_after_transcription;
        let clipboard_error = if should_copy {
            self.clipboard_writer.write_text(&transcript.text).err()
        } else {
            None
        };
        let copied_to_clipboard = should_copy && clipboard_error.is_none();
        let paste_error = if settings.paste_after_transcription && copied_to_clipboard {
            self.input_paster.paste_current_clipboard().err()
        } else {
            None
        };
        let pasted_to_active_input =
            settings.paste_after_transcription && copied_to_clipboard && paste_error.is_none();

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
            retained_audio_path: Some(audio_input.path.clone()),
        };
        self.finish_local_steps(history_id, &audio_input.path, settings, &mut result);
        Ok(result)
    }

    fn finish_local_steps(
        &self,
        history_id: &str,
        pending_path: &Path,
        settings: &ManualTranscriptionSettings,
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

        if settings.save_transcription_history && !result.history_saved {
            // Pending audio remains recoverable until the database has the transcript.
            let stored_path = result
                .retained_audio_path
                .as_deref()
                .filter(|_| settings.save_audio_files && result.audio_delete_error.is_none());
            match self.save_history_entry(history_id, result, stored_path) {
                Ok(()) => {
                    result.history_id = Some(history_id.into());
                    result.history_saved = true;
                }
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
    ) -> Result<(), String> {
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

trait HistorySink: Send + Sync {
    fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<(), String>;
    fn update_audio(
        &self,
        id: &str,
        path: Option<&str>,
        deleted: bool,
        error: Option<&str>,
    ) -> Result<(), String>;
}

impl HistorySink for HistoryRepository {
    fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<(), String> {
        HistoryRepository::save_transcription(self, entry)
    }

    fn update_audio(
        &self,
        id: &str,
        path: Option<&str>,
        deleted: bool,
        error: Option<&str>,
    ) -> Result<(), String> {
        self.update_transcription_audio(id, path, deleted, error)
    }
}

trait ClipboardSink: Send + Sync {
    fn write_text(&self, text: &str) -> Result<(), String>;
}

trait InputPasteSink: Send + Sync {
    fn paste_current_clipboard(&self) -> Result<(), String>;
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
        self.app
            .clipboard()
            .write_text(text.to_string())
            .map_err(|error| format!("failed to copy transcript to the system clipboard: {error}"))
    }
}

struct ActiveInputPaster;

impl InputPasteSink for ActiveInputPaster {
    fn paste_current_clipboard(&self) -> Result<(), String> {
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

        Ok(())
    }
}

trait FileSystem: Send + Sync {
    fn is_file(&self, path: &Path) -> bool;
    fn remove_file(&self, path: &Path) -> Result<(), String>;
    fn retain_file(&self, path: &Path) -> Result<PathBuf, String>;
}

struct StdFileSystem;

impl FileSystem for StdFileSystem {
    fn is_file(&self, path: &Path) -> bool {
        crate::recording_files::open_recording(path).is_ok()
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

#[cfg(test)]
mod tests {
    use super::{
        ClipboardSink, FileSystem, HistorySink, InputPasteSink, ManualTranscriptionFlow,
        ManualTranscriptionSettings,
    };
    use crate::history_repository::NewHistoryTranscription;
    use crate::transcription::{
        AudioInput, Transcript, TranscriptionOptions, TranscriptionOutcome, TranscriptionProvider,
        TranscriptionProviderError, TranscriptionService,
    };
    use std::{
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    #[test]
    fn run_saves_history_copies_clipboard_and_deletes_audio_by_default() {
        let clipboard = Arc::new(FakeClipboard::default());
        let history = Arc::new(FakeHistoryRepository::default());
        let file_system = Arc::new(FakeFileSystem::default());
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            history.clone(),
            clipboard.clone(),
            Arc::new(FakeInputPaster::default()),
            file_system.clone(),
        );
        let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            audio_input.clone(),
            &ManualTranscriptionSettings {
                default_language: Some("en-US".to_string()),
                auto_copy: true,
                save_audio_files: false,
                save_transcription_history: true,
                paste_after_transcription: false,
            },
        ))
        .expect("manual flow should succeed");

        assert_eq!(result.transcript.text, "Transcript text");
        assert_eq!(result.transcript.language.as_deref(), Some("en-US"));
        assert!(result.history_saved);
        assert!(result.history_id.is_some());
        assert!(result.copied_to_clipboard);
        assert_eq!(result.clipboard_error, None);
        assert!(result.audio_deleted);
        assert_eq!(result.audio_delete_error, None);
        assert_eq!(result.retained_audio_path, None);
        assert_eq!(
            clipboard
                .writes
                .lock()
                .expect("clipboard writes lock should succeed")
                .as_slice(),
            &[String::from("Transcript text")]
        );
        assert_eq!(
            file_system
                .deleted_paths
                .lock()
                .expect("deleted paths lock should succeed")
                .as_slice(),
            &[PathBuf::from("recording.wav")]
        );

        let saved_entries = history
            .saved_entries
            .lock()
            .expect("saved entries lock should succeed");
        assert_eq!(saved_entries.len(), 1);
        assert_eq!(saved_entries[0].text, "Transcript text");
        assert_eq!(saved_entries[0].language.as_deref(), Some("en-US"));
        assert_eq!(saved_entries[0].audio_path, None);
        assert!(saved_entries[0].audio_deleted);
        assert!(saved_entries[0].copied_to_clipboard);
        assert_eq!(saved_entries[0].error, None);
    }

    #[test]
    fn run_retains_audio_and_skips_optional_side_effects_when_disabled() {
        let clipboard = Arc::new(FakeClipboard::default());
        let history = Arc::new(FakeHistoryRepository::default());
        let file_system = Arc::new(FakeFileSystem::default());
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            history.clone(),
            clipboard.clone(),
            Arc::new(FakeInputPaster::default()),
            file_system.clone(),
        );
        let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            audio_input.clone(),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: false,
                save_audio_files: true,
                save_transcription_history: false,
                paste_after_transcription: false,
            },
        ))
        .expect("manual flow should succeed");

        assert!(!result.history_saved);
        assert_eq!(result.history_id, None);
        assert_eq!(result.history_error, None);
        assert!(!result.copied_to_clipboard);
        assert_eq!(result.clipboard_error, None);
        assert!(!result.audio_deleted);
        assert_eq!(result.audio_delete_error, None);
        assert_eq!(
            result.retained_audio_path,
            Some(PathBuf::from("recording.wav"))
        );
        assert!(clipboard
            .writes
            .lock()
            .expect("clipboard writes lock should succeed")
            .is_empty());
        assert!(history
            .saved_entries
            .lock()
            .expect("saved entries lock should succeed")
            .is_empty());
        assert!(file_system
            .deleted_paths
            .lock()
            .expect("deleted paths lock should succeed")
            .is_empty());
    }

    #[test]
    fn run_surfaces_non_fatal_clipboard_and_audio_cleanup_errors() {
        let clipboard = Arc::new(FakeClipboard {
            error: Mutex::new(Some("clipboard unavailable".to_string())),
            ..Default::default()
        });
        let history = Arc::new(FakeHistoryRepository::default());
        let file_system = Arc::new(FakeFileSystem {
            delete_error: Mutex::new(Some("permission denied".to_string())),
            ..Default::default()
        });
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            history.clone(),
            clipboard,
            Arc::new(FakeInputPaster::default()),
            file_system,
        );
        let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            audio_input.clone(),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: true,
                save_audio_files: false,
                save_transcription_history: true,
                paste_after_transcription: false,
            },
        ))
        .expect("manual flow should keep transcript results even when side effects fail");

        assert!(!result.copied_to_clipboard);
        assert_eq!(
            result.clipboard_error.as_deref(),
            Some("clipboard unavailable")
        );
        assert!(!result.audio_deleted);
        assert_eq!(
            result.audio_delete_error.as_deref(),
            Some("permission denied")
        );
        assert_eq!(
            result.retained_audio_path,
            Some(PathBuf::from("recording.wav"))
        );
        assert!(result.history_saved);

        let saved_entries = history
            .saved_entries
            .lock()
            .expect("saved entries lock should succeed");
        assert_eq!(
            saved_entries[0].audio_path.as_deref(),
            Some("recording.wav")
        );
        assert!(!saved_entries[0].audio_deleted);
        assert!(!saved_entries[0].copied_to_clipboard);
        assert_eq!(
            saved_entries[0].error.as_deref(),
            Some("clipboard unavailable; permission denied")
        );
    }

    #[test]
    fn run_reports_history_save_failures_without_failing_transcription() {
        let history = Arc::new(FakeHistoryRepository {
            save_error: Mutex::new(Some("database busy".to_string())),
            ..Default::default()
        });
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            history.clone(),
            Arc::new(FakeClipboard::default()),
            Arc::new(FakeInputPaster::default()),
            Arc::new(FakeFileSystem::default()),
        );

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: false,
                save_audio_files: false,
                save_transcription_history: true,
                paste_after_transcription: false,
            },
        ))
        .expect("manual flow should still return the transcript");

        assert!(!result.history_saved);
        assert!(!result.audio_deleted);
        assert_eq!(
            result.retained_audio_path.as_deref(),
            Some(Path::new("recording.wav"))
        );
        assert_eq!(result.history_id, None);
        assert_eq!(
            result.history_error.as_deref(),
            Some("failed to save transcription history: database busy")
        );
        assert!(history
            .saved_entries
            .lock()
            .expect("saved entries lock should succeed")
            .is_empty());
    }

    #[test]
    fn retry_after_database_failure_reuses_transcript_without_repeating_side_effects() {
        use crate::recorder::{CompletedRecording, StoppedRecording};
        let history = Arc::new(FakeHistoryRepository {
            save_error: Mutex::new(Some("database busy".into())),
            ..Default::default()
        });
        let clipboard = Arc::new(FakeClipboard::default());
        let files = Arc::new(FakeFileSystem::default());
        let provider = Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text"));
        let flow = manual_flow_for_tests(
            provider.clone(),
            history.clone(),
            clipboard.clone(),
            Arc::new(FakeInputPaster::default()),
            files.clone(),
        );
        let recording = StoppedRecording {
            session_id: "recording-test".into(),
            audio_input: AudioInput::new("recording.wav".into(), "audio/wav", Some(3210)),
            input_device_name: "test mic".into(),
            sample_rate_hz: 48_000,
            channels: 1,
            file_size_bytes: 100,
            limit_reached: false,
        };
        let transcription = Arc::new(tauri::async_runtime::Mutex::default());
        let completed = || CompletedRecording {
            recording: recording.clone(),
            transcription: transcription.clone(),
        };
        let settings = ManualTranscriptionSettings {
            default_language: None,
            auto_copy: true,
            save_audio_files: false,
            save_transcription_history: true,
            paste_after_transcription: false,
        };
        let in_progress = transcription.try_lock().unwrap();
        assert!(
            tauri::async_runtime::block_on(flow.run_recording(completed(), settings.clone()))
                .is_err()
        );
        drop(in_progress);

        let first =
            tauri::async_runtime::block_on(flow.run_recording(completed(), settings.clone()))
                .unwrap();
        assert!(first.history_error.is_some());
        assert!(files.deleted_paths.lock().unwrap().is_empty());
        let retry =
            tauri::async_runtime::block_on(flow.run_recording(completed(), settings.clone()))
                .unwrap();
        assert!(retry.history_saved);
        assert!(retry.audio_deleted);
        assert_eq!(retry.transcript, first.transcript);
        assert_eq!(
            tauri::async_runtime::block_on(flow.run_recording(completed(), settings)).unwrap(),
            retry
        );
        assert_eq!(provider.calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(history.saved_entries.lock().unwrap().len(), 1);
        assert_eq!(clipboard.writes.lock().unwrap().len(), 1);
        assert_eq!(files.deleted_paths.lock().unwrap().len(), 1);
    }

    #[test]
    fn run_returns_error_when_local_audio_file_is_missing() {
        let clipboard = Arc::new(FakeClipboard::default());
        let history = Arc::new(FakeHistoryRepository::default());
        let file_system = Arc::new(FakeFileSystem {
            file_exists: Mutex::new(false),
            ..Default::default()
        });
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            history.clone(),
            clipboard.clone(),
            Arc::new(FakeInputPaster::default()),
            file_system.clone(),
        );

        let error = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            AudioInput::new(PathBuf::from("missing.wav"), "audio/wav", Some(3210)),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: true,
                save_audio_files: false,
                save_transcription_history: true,
                paste_after_transcription: false,
            },
        ))
        .expect_err("manual flow should fail when the local audio file is missing");

        assert_eq!(
            error,
            "The completed recording is no longer available at missing.wav."
        );
        assert!(clipboard
            .writes
            .lock()
            .expect("clipboard writes lock should succeed")
            .is_empty());
        assert!(history
            .saved_entries
            .lock()
            .expect("saved entries lock should succeed")
            .is_empty());
        assert!(file_system
            .deleted_paths
            .lock()
            .expect("deleted paths lock should succeed")
            .is_empty());
    }

    #[test]
    fn run_pastes_after_copying_when_requested() {
        let clipboard = Arc::new(FakeClipboard::default());
        let input_paster = Arc::new(FakeInputPaster::default());
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            Arc::new(FakeHistoryRepository::default()),
            clipboard.clone(),
            input_paster.clone(),
            Arc::new(FakeFileSystem::default()),
        );

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: false,
                save_audio_files: false,
                save_transcription_history: false,
                paste_after_transcription: true,
            },
        ))
        .expect("manual flow should paste after transcribing");

        assert!(result.copied_to_clipboard);
        assert!(result.pasted_to_active_input);
        assert_eq!(result.clipboard_error, None);
        assert_eq!(result.paste_error, None);
        assert_eq!(
            clipboard
                .writes
                .lock()
                .expect("clipboard writes lock should succeed")
                .as_slice(),
            &[String::from("Transcript text")]
        );
        assert_eq!(
            *input_paster
                .paste_calls
                .lock()
                .expect("paste calls lock should succeed"),
            1
        );
    }

    #[test]
    fn run_surfaces_non_fatal_paste_errors() {
        let input_paster = Arc::new(FakeInputPaster {
            error: Mutex::new(Some("simulated input denied".to_string())),
            ..Default::default()
        });
        let flow = manual_flow_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            Arc::new(FakeHistoryRepository::default()),
            Arc::new(FakeClipboard::default()),
            input_paster,
            Arc::new(FakeFileSystem::default()),
        );

        let result = tauri::async_runtime::block_on(flow.run(
            "recording-test",
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            &ManualTranscriptionSettings {
                default_language: None,
                auto_copy: false,
                save_audio_files: false,
                save_transcription_history: false,
                paste_after_transcription: true,
            },
        ))
        .expect("manual flow should keep the transcript when paste fails");

        assert!(result.copied_to_clipboard);
        assert!(!result.pasted_to_active_input);
        assert_eq!(
            result.paste_error.as_deref(),
            Some("simulated input denied")
        );
    }

    fn manual_flow_for_tests(
        provider: Arc<dyn TranscriptionProvider>,
        history_repository: Arc<dyn HistorySink>,
        clipboard_writer: Arc<dyn ClipboardSink>,
        input_paster: Arc<dyn InputPasteSink>,
        file_system: Arc<dyn FileSystem>,
    ) -> ManualTranscriptionFlow {
        ManualTranscriptionFlow::with_dependencies(
            TranscriptionService::new(provider),
            history_repository,
            clipboard_writer,
            input_paster,
            file_system,
        )
    }

    struct FakeTranscriptionProvider {
        transcript_text: String,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl FakeTranscriptionProvider {
        fn succeed_with(text: &str) -> Self {
            Self {
                transcript_text: text.to_string(),
                calls: Default::default(),
            }
        }
    }

    #[async_trait::async_trait]
    impl TranscriptionProvider for FakeTranscriptionProvider {
        async fn transcribe(
            &self,
            input: AudioInput,
            options: TranscriptionOptions,
        ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(TranscriptionOutcome {
                transcript: Transcript {
                    text: self.transcript_text.clone(),
                    provider: "gemini".to_string(),
                    model: Some("gemini-2.5-flash".to_string()),
                    language: options.language,
                    duration_ms: input.duration_ms,
                },
                remote_cleanup_error: None,
            })
        }

        fn name(&self) -> &'static str {
            "gemini"
        }

        fn capabilities(&self) -> crate::transcription::ProviderCapabilities {
            crate::transcription::ProviderCapabilities::new(true, false, false)
        }
    }

    #[derive(Default)]
    struct FakeHistoryRepository {
        saved_entries: Mutex<Vec<NewHistoryTranscription>>,
        save_error: Mutex<Option<String>>,
    }

    impl HistorySink for FakeHistoryRepository {
        fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<(), String> {
            if let Some(error) = self
                .save_error
                .lock()
                .expect("save_error lock should succeed")
                .take()
            {
                return Err(error);
            }

            self.saved_entries
                .lock()
                .expect("saved_entries lock should succeed")
                .push(entry.clone());
            Ok(())
        }

        fn update_audio(
            &self,
            id: &str,
            path: Option<&str>,
            deleted: bool,
            error: Option<&str>,
        ) -> Result<(), String> {
            let mut entries = self.saved_entries.lock().unwrap();
            let entry = entries.iter_mut().find(|entry| entry.id == id).unwrap();
            entry.audio_path = path.map(str::to_owned);
            entry.audio_deleted = deleted;
            entry.error = error.map(str::to_owned);
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeClipboard {
        writes: Mutex<Vec<String>>,
        error: Mutex<Option<String>>,
    }

    impl ClipboardSink for FakeClipboard {
        fn write_text(&self, text: &str) -> Result<(), String> {
            if let Some(error) = self.error.lock().expect("error lock should succeed").take() {
                return Err(error);
            }

            self.writes
                .lock()
                .expect("writes lock should succeed")
                .push(text.to_string());
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeInputPaster {
        paste_calls: Mutex<u32>,
        error: Mutex<Option<String>>,
    }

    impl InputPasteSink for FakeInputPaster {
        fn paste_current_clipboard(&self) -> Result<(), String> {
            *self
                .paste_calls
                .lock()
                .expect("paste calls lock should succeed") += 1;

            if let Some(error) = self.error.lock().expect("error lock should succeed").take() {
                return Err(error);
            }

            Ok(())
        }
    }

    struct FakeFileSystem {
        file_exists: Mutex<bool>,
        deleted_paths: Mutex<Vec<PathBuf>>,
        delete_error: Mutex<Option<String>>,
    }

    impl Default for FakeFileSystem {
        fn default() -> Self {
            Self {
                file_exists: Mutex::new(true),
                deleted_paths: Mutex::new(Vec::new()),
                delete_error: Mutex::new(None),
            }
        }
    }

    impl FileSystem for FakeFileSystem {
        fn is_file(&self, _path: &Path) -> bool {
            *self
                .file_exists
                .lock()
                .expect("file_exists lock should succeed")
        }

        fn remove_file(&self, path: &Path) -> Result<(), String> {
            if let Some(error) = self
                .delete_error
                .lock()
                .expect("delete_error lock should succeed")
                .take()
            {
                return Err(error);
            }

            self.deleted_paths
                .lock()
                .expect("deleted_paths lock should succeed")
                .push(path.to_path_buf());
            Ok(())
        }

        fn retain_file(&self, path: &Path) -> Result<PathBuf, String> {
            Ok(path.to_path_buf())
        }
    }
}
