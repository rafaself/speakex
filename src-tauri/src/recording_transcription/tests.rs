use super::effects::{ClipboardSink, FileSystem, HistorySink, InputPasteSink};
use super::{RecordingSubmission, RecordingTranscription, RecordingTranscriptionSettings};
use crate::history_repository::NewHistoryTranscription;
use crate::recorder::{CompletedRecording, StoppedRecording};
use crate::transcription::providers::OPENROUTER_MODELS;
use crate::transcription::providers::WHISPER_MODELS;
use crate::transcription::TranscriptionModel;
use crate::transcription::{
    AudioInput, ProviderId, Transcript, TranscriptionOptions, TranscriptionOutcome,
    TranscriptionProvider, TranscriptionProviderError, TranscriptionService,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[test]
fn run_saves_history_copies_clipboard_and_deletes_audio_by_default() {
    let clipboard = Arc::new(FakeClipboard::default());
    let history = Arc::new(FakeHistoryRepository::default());
    let file_system = Arc::new(FakeFileSystem::default());
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        history.clone(),
        clipboard.clone(),
        Arc::new(FakeInputPaster::default()),
        file_system.clone(),
    );
    let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

    let result = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            audio_input.clone(),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: Some("en-US".to_string()),
                auto_copy: true,
                save_audio_files: false,
                paste_after_transcription: false,
            },
        ),
    )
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
    let history = Arc::new(FakeHistoryRepository::disabled());
    let file_system = Arc::new(FakeFileSystem::default());
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        history.clone(),
        clipboard.clone(),
        Arc::new(FakeInputPaster::default()),
        file_system.clone(),
    );
    let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

    let result = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            audio_input.clone(),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: None,
                auto_copy: false,
                save_audio_files: true,
                paste_after_transcription: false,
            },
        ),
    )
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
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        history.clone(),
        clipboard,
        Arc::new(FakeInputPaster::default()),
        file_system,
    );
    let audio_input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));

    let result = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            audio_input.clone(),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: None,
                auto_copy: true,
                save_audio_files: false,
                paste_after_transcription: false,
            },
        ),
    )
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
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        history.clone(),
        Arc::new(FakeClipboard::default()),
        Arc::new(FakeInputPaster::default()),
        Arc::new(FakeFileSystem::default()),
    );

    let result = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: None,
                auto_copy: false,
                save_audio_files: false,
                paste_after_transcription: false,
            },
        ),
    )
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
    retry_after_database_failure(true);
}

#[test]
fn retry_respects_history_being_turned_off_after_database_failure() {
    retry_after_database_failure(false);
}

fn retry_after_database_failure(history_enabled_at_retry: bool) {
    let history = Arc::new(FakeHistoryRepository {
        save_error: Mutex::new(Some("database busy".into())),
        ..Default::default()
    });
    let clipboard = Arc::new(FakeClipboard::default());
    let files = Arc::new(FakeFileSystem::default());
    let provider = Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text"));
    let flow = transcription_for_tests(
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
        max_duration_ms: 15 * 60 * 1000,
        limit_reached: false,
        limit_reason: None,
    };
    let transcription = Arc::new(tauri::async_runtime::Mutex::default());
    let completed = || CompletedRecording {
        recording: recording.clone(),
        transcription: transcription.clone(),
    };
    let settings = RecordingTranscriptionSettings {
        provider: Some(ProviderId::Gemini),
        model: None,
        default_language: None,
        auto_copy: true,
        save_audio_files: false,
        paste_after_transcription: false,
    };
    let in_progress = transcription.try_lock().unwrap();
    assert!(tauri::async_runtime::block_on(flow.run_recording(
        completed(),
        settings.clone(),
        RecordingSubmission::Transcribe {
            expected_provider: ProviderId::Gemini
        }
    ))
    .is_err());
    drop(in_progress);

    let first = tauri::async_runtime::block_on(flow.run_recording(
        completed(),
        settings.clone(),
        RecordingSubmission::Transcribe {
            expected_provider: ProviderId::Gemini,
        },
    ))
    .unwrap();
    assert!(first.history_error.is_some());
    assert!(files.deleted_paths.lock().unwrap().is_empty());
    history
        .disabled
        .store(!history_enabled_at_retry, Ordering::Relaxed);
    let retry = tauri::async_runtime::block_on(flow.run_recording(
        completed(),
        RecordingTranscriptionSettings {
            provider: None,
            ..settings.clone()
        },
        RecordingSubmission::RetryLocal,
    ))
    .unwrap();
    assert_eq!(retry.history_saved, history_enabled_at_retry);
    assert_eq!(retry.history_error, None);
    assert!(retry.audio_deleted);
    assert_eq!(retry.transcript, first.transcript);
    assert_eq!(
        tauri::async_runtime::block_on(flow.run_recording(
            completed(),
            settings,
            RecordingSubmission::Transcribe {
                expected_provider: ProviderId::Gemini
            }
        ))
        .unwrap(),
        retry
    );
    assert_eq!(provider.calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(
        history.saved_entries.lock().unwrap().len(),
        usize::from(history_enabled_at_retry)
    );
    assert_eq!(clipboard.writes.lock().unwrap().len(), 1);
    assert_eq!(files.deleted_paths.lock().unwrap().len(), 1);
}

#[test]
fn a_recording_pins_the_selected_model_through_retries_and_provider_switches() {
    let gemini = Arc::new(FakeTranscriptionProvider::succeed_with("Gemini result"));
    let openrouter = Arc::new(FakeTranscriptionProvider {
        model: OPENROUTER_MODELS[0].id,
        models: OPENROUTER_MODELS,
        next_error: Mutex::new(Some("simulated upstream error".into())),
        ..FakeTranscriptionProvider::succeed_with("OpenRouter result")
    });
    let history = Arc::new(FakeHistoryRepository::default());
    let flow = RecordingTranscription::with_dependencies(
        TranscriptionService::new([
            (
                ProviderId::Gemini,
                gemini.clone() as Arc<dyn TranscriptionProvider>,
            ),
            (
                ProviderId::OpenRouter,
                openrouter.clone() as Arc<dyn TranscriptionProvider>,
            ),
        ]),
        history.clone(),
        Arc::new(FakeClipboard::default()),
        Arc::new(FakeInputPaster::default()),
        Arc::new(FakeFileSystem::default()),
    );
    let recording = StoppedRecording {
        session_id: "recording-test".into(),
        audio_input: AudioInput::new("recording.wav".into(), "audio/wav", Some(100)),
        input_device_name: "test mic".into(),
        sample_rate_hz: 48_000,
        channels: 1,
        file_size_bytes: 100,
        max_duration_ms: 15 * 60 * 1000,
        limit_reached: false,
        limit_reason: None,
    };
    let transcription = Arc::new(tauri::async_runtime::Mutex::default());
    let run = |provider, model, submission| {
        tauri::async_runtime::block_on(flow.run_recording(
            CompletedRecording {
                recording: recording.clone(),
                transcription: transcription.clone(),
            },
            RecordingTranscriptionSettings {
                provider,
                model,
                save_audio_files: true,
                ..Default::default()
            },
            submission,
        ))
    };

    let first = run(
        Some(ProviderId::Gemini),
        None,
        RecordingSubmission::Transcribe {
            expected_provider: ProviderId::Gemini,
        },
    )
    .unwrap();
    assert_eq!(first.transcript.provider, "gemini");
    assert_eq!(
        first.transcript.model.as_deref(),
        Some("fake-transcription-model")
    );

    let changed = run(
        Some(ProviderId::OpenRouter),
        Some(OPENROUTER_MODELS[1].id),
        RecordingSubmission::Transcribe {
            expected_provider: ProviderId::OpenRouter,
        },
    );
    assert!(changed.unwrap_err().contains("set to use Gemini"));
    assert_eq!(
        openrouter.calls.load(std::sync::atomic::Ordering::Relaxed),
        0
    );

    let failed = run(
        Some(ProviderId::OpenRouter),
        Some(OPENROUTER_MODELS[1].id),
        RecordingSubmission::SwitchProvider {
            provider: ProviderId::OpenRouter,
        },
    );
    assert!(failed.unwrap_err().contains("simulated upstream error"));

    let switched = run(
        Some(ProviderId::OpenRouter),
        Some(OPENROUTER_MODELS[2].id),
        RecordingSubmission::Transcribe {
            expected_provider: ProviderId::OpenRouter,
        },
    )
    .unwrap();
    assert_eq!(switched.transcript.provider, "openrouter");
    assert_eq!(
        switched.transcript.model.as_deref(),
        Some(OPENROUTER_MODELS[1].id)
    );
    assert_ne!(switched.history_id, first.history_id);
    assert_eq!(history.saved_entries.lock().unwrap().len(), 2);

    let cached = run(
        Some(ProviderId::Gemini),
        None,
        RecordingSubmission::SwitchProvider {
            provider: ProviderId::Gemini,
        },
    )
    .unwrap();
    assert_eq!(cached, first);
    assert_eq!(gemini.calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    let cached_openrouter = run(
        Some(ProviderId::OpenRouter),
        Some(OPENROUTER_MODELS[2].id),
        RecordingSubmission::SwitchProvider {
            provider: ProviderId::OpenRouter,
        },
    )
    .unwrap();
    assert_eq!(cached_openrouter, switched);
    assert_eq!(
        transcription.try_lock().unwrap().attempted.unwrap().model,
        OPENROUTER_MODELS[1].id
    );
    assert_eq!(
        openrouter.calls.load(std::sync::atomic::Ordering::Relaxed),
        2
    );
}

#[test]
fn failed_local_transcription_keeps_audio_and_retries_the_pinned_model() {
    let provider = ProviderId::LocalWhisper;
    let local = Arc::new(FakeTranscriptionProvider {
        model: WHISPER_MODELS[1].id,
        models: WHISPER_MODELS,
        next_error: Mutex::new(Some("Local inference failed.".into())),
        ..FakeTranscriptionProvider::succeed_with("Local transcript")
    });
    let history = Arc::new(FakeHistoryRepository::default());
    let clipboard = Arc::new(FakeClipboard::default());
    let files = Arc::new(FakeFileSystem::default());
    let flow = RecordingTranscription::with_dependencies(
        TranscriptionService::new([(provider, local as Arc<dyn TranscriptionProvider>)]),
        history.clone(),
        clipboard.clone(),
        Arc::new(FakeInputPaster::default()),
        files.clone(),
    );
    let recording = StoppedRecording {
        session_id: "offline-test".into(),
        audio_input: AudioInput::new("recording.wav".into(), "audio/wav", Some(100)),
        input_device_name: "test mic".into(),
        sample_rate_hz: 48_000,
        channels: 1,
        file_size_bytes: 100,
        max_duration_ms: 15 * 60 * 1000,
        limit_reached: false,
        limit_reason: None,
    };
    let transcription = Arc::new(tauri::async_runtime::Mutex::default());
    let submit = |model| {
        tauri::async_runtime::block_on(flow.run_recording(
            CompletedRecording {
                recording: recording.clone(),
                transcription: transcription.clone(),
            },
            RecordingTranscriptionSettings {
                provider: Some(provider),
                model: Some(model),
                auto_copy: true,
                ..Default::default()
            },
            RecordingSubmission::Transcribe {
                expected_provider: provider,
            },
        ))
    };

    assert!(submit(WHISPER_MODELS[1].id)
        .unwrap_err()
        .contains("Local inference failed"));
    assert!(files.deleted_paths.lock().unwrap().is_empty());
    assert!(history.saved_entries.lock().unwrap().is_empty());
    assert!(clipboard.writes.lock().unwrap().is_empty());

    let result = submit(WHISPER_MODELS[0].id).unwrap();
    assert_eq!(result.transcript.provider, provider.as_str());
    assert_eq!(
        result.transcript.model.as_deref(),
        Some(WHISPER_MODELS[1].id)
    );
    assert!(result.audio_deleted);
    assert_eq!(history.saved_entries.lock().unwrap().len(), 1);
    assert_eq!(
        clipboard.writes.lock().unwrap().as_slice(),
        ["Local transcript"]
    );
}

#[test]
fn run_returns_error_when_local_audio_file_is_missing() {
    let clipboard = Arc::new(FakeClipboard::default());
    let history = Arc::new(FakeHistoryRepository::default());
    let file_system = Arc::new(FakeFileSystem {
        file_exists: Mutex::new(false),
        ..Default::default()
    });
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        history.clone(),
        clipboard.clone(),
        Arc::new(FakeInputPaster::default()),
        file_system.clone(),
    );

    let error = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            AudioInput::new(PathBuf::from("missing.wav"), "audio/wav", Some(3210)),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: None,
                auto_copy: true,
                save_audio_files: false,
                paste_after_transcription: false,
            },
        ),
    )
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
    let flow = transcription_for_tests(
        Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
        Arc::new(FakeHistoryRepository::disabled()),
        clipboard.clone(),
        input_paster.clone(),
        Arc::new(FakeFileSystem::default()),
    );

    let result = tauri::async_runtime::block_on(
        flow.run(
            "recording-test",
            flow.transcription_service
                .target(ProviderId::Gemini, None)
                .unwrap(),
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            &RecordingTranscriptionSettings {
                provider: Some(ProviderId::Gemini),
                model: None,
                default_language: None,
                auto_copy: false,
                save_audio_files: false,
                paste_after_transcription: true,
            },
        ),
    )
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
    for paste_error in [Some("simulated input failure"), None] {
        let input_paster = Arc::new(FakeInputPaster {
            error: Mutex::new(paste_error.map(str::to_owned)),
            permission_required: paste_error.is_none(),
            ..Default::default()
        });
        let clipboard = Arc::new(FakeClipboard::default());
        let flow = transcription_for_tests(
            Arc::new(FakeTranscriptionProvider::succeed_with("Transcript text")),
            Arc::new(FakeHistoryRepository::disabled()),
            clipboard.clone(),
            input_paster,
            Arc::new(FakeFileSystem::default()),
        );

        let result = tauri::async_runtime::block_on(
            flow.run(
                "recording-test",
                flow.transcription_service
                    .target(ProviderId::Gemini, None)
                    .unwrap(),
                AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
                &RecordingTranscriptionSettings {
                    provider: Some(ProviderId::Gemini),
                    model: None,
                    default_language: None,
                    auto_copy: false,
                    save_audio_files: false,
                    paste_after_transcription: true,
                },
            ),
        )
        .expect("transcription should complete when paste is unavailable");

        assert!(result.copied_to_clipboard);
        assert!(!result.pasted_to_active_input);
        assert_eq!(*clipboard.writes.lock().unwrap(), ["Transcript text"]);
        assert_eq!(result.paste_error.as_deref(), paste_error);
    }
}

fn transcription_for_tests(
    provider: Arc<dyn TranscriptionProvider>,
    history_repository: Arc<dyn HistorySink>,
    clipboard_writer: Arc<dyn ClipboardSink>,
    input_paster: Arc<dyn InputPasteSink>,
    file_system: Arc<dyn FileSystem>,
) -> RecordingTranscription {
    RecordingTranscription::with_dependencies(
        TranscriptionService::new([(ProviderId::Gemini, provider)]),
        history_repository,
        clipboard_writer,
        input_paster,
        file_system,
    )
}

struct FakeTranscriptionProvider {
    transcript_text: String,
    model: &'static str,
    models: &'static [TranscriptionModel],
    next_error: Mutex<Option<String>>,
    calls: std::sync::atomic::AtomicUsize,
}

impl FakeTranscriptionProvider {
    fn succeed_with(text: &str) -> Self {
        Self {
            transcript_text: text.to_string(),
            model: "fake-transcription-model",
            models: &[],
            next_error: Default::default(),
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
        if let Some(error) = self.next_error.lock().unwrap().take() {
            return Err(error.into());
        }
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

    fn default_model(&self) -> &'static str {
        self.model
    }

    fn models(&self) -> &'static [TranscriptionModel] {
        self.models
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
    disabled: AtomicBool,
    saved_entries: Mutex<Vec<NewHistoryTranscription>>,
    save_error: Mutex<Option<String>>,
}

impl FakeHistoryRepository {
    fn disabled() -> Self {
        Self {
            disabled: AtomicBool::new(true),
            ..Self::default()
        }
    }
}

impl HistorySink for FakeHistoryRepository {
    fn save_transcription(&self, entry: &NewHistoryTranscription) -> Result<bool, String> {
        if self.disabled.load(Ordering::Relaxed) {
            return Ok(false);
        }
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
        Ok(true)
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
    permission_required: bool,
}

#[async_trait::async_trait]
impl InputPasteSink for FakeInputPaster {
    async fn paste_current_clipboard(&self) -> Result<bool, String> {
        *self
            .paste_calls
            .lock()
            .expect("paste calls lock should succeed") += 1;

        if let Some(error) = self.error.lock().expect("error lock should succeed").take() {
            return Err(error);
        }

        Ok(!self.permission_required)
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
