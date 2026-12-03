mod effects;
#[cfg(test)]
mod tests;

pub(crate) use self::effects::write_transcript_to_clipboard;
use self::effects::LocalEffects;
#[cfg(test)]
use self::effects::{ClipboardSink, FileSystem, HistorySink, InputPasteSink};
use crate::app_settings::TranscriptionSettings;
use crate::history_repository::HistoryRepository;
use crate::recorder::CompletedRecording;
use crate::transcription::{
    AudioInput, ProviderId, Transcript, TranscriptionOptions, TranscriptionService,
    TranscriptionTarget,
};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::sync::Arc;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Runtime};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordingTranscriptionSettings {
    pub provider: Option<ProviderId>,
    pub model: Option<&'static str>,
    pub default_language: Option<String>,
    pub auto_copy: bool,
    pub save_audio_files: bool,
    pub save_transcription_history: bool,
    pub paste_after_transcription: bool,
}

impl From<TranscriptionSettings> for RecordingTranscriptionSettings {
    fn from(settings: TranscriptionSettings) -> Self {
        Self {
            provider: settings.provider,
            model: settings.model,
            default_language: settings.default_language,
            auto_copy: settings.auto_copy,
            save_audio_files: settings.save_audio_files,
            save_transcription_history: settings.save_transcription_history,
            paste_after_transcription: false,
        }
    }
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

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum RecordingSubmission {
    Transcribe { expected_provider: ProviderId },
    RetryLocal,
    SwitchProvider { provider: ProviderId },
}

struct CachedTranscription {
    target: TranscriptionTarget,
    result: RunCompletedRecordingTranscriptionResult,
    settings: RecordingTranscriptionSettings,
    source_path: PathBuf,
}

#[derive(Default)]
pub(crate) struct RecordingTranscriptionState {
    attempted: Option<TranscriptionTarget>,
    completed: BTreeMap<ProviderId, CachedTranscription>,
    retained_path: Option<PathBuf>,
    discarded: bool,
}

impl RecordingTranscriptionState {
    pub(crate) fn discard(&mut self) {
        self.discarded = true;
        self.completed.clear();
        self.retained_path = None;
    }

    fn attempted_provider(&self) -> Option<ProviderId> {
        self.attempted.map(|target| target.provider)
    }

    fn audio_path<'a>(&'a self, original: &'a Path) -> &'a Path {
        self.retained_path.as_deref().unwrap_or(original)
    }

    fn has_result(&self) -> bool {
        self.attempted_provider()
            .is_some_and(|provider| self.completed.contains_key(&provider))
    }

    fn can_retry_local_steps(&self) -> bool {
        self.attempted_provider()
            .and_then(|provider| self.completed.get(&provider))
            .is_some_and(|cached| {
                cached.result.history_error.is_some() || cached.result.audio_delete_error.is_some()
            })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletedTranscriptionStatus {
    attempted_provider: Option<ProviderId>,
    has_audio: bool,
    has_result: bool,
    can_retry_local_steps: bool,
}

pub(crate) fn completed_status(
    completed: &CompletedRecording,
) -> Result<CompletedTranscriptionStatus, String> {
    let state = completed
        .transcription
        .try_lock()
        .map_err(|_| "Transcription is already running for this recording.")?;
    let path = state.audio_path(&completed.recording.audio_input.path);
    Ok(CompletedTranscriptionStatus {
        attempted_provider: state.attempted_provider(),
        has_audio: crate::recording_files::open_recording(path).is_ok(),
        has_result: state.has_result(),
        can_retry_local_steps: state.can_retry_local_steps(),
    })
}

#[derive(Clone)]
pub struct RecordingTranscription {
    transcription_service: TranscriptionService,
    effects: LocalEffects,
}

impl RecordingTranscription {
    pub fn new<R: Runtime>(
        transcription_service: TranscriptionService,
        history_repository: HistoryRepository,
        app: AppHandle<R>,
    ) -> Self {
        Self {
            transcription_service,
            effects: LocalEffects::new(history_repository, app),
        }
    }

    #[cfg(test)]
    fn with_dependencies(
        transcription_service: TranscriptionService,
        history_repository: Arc<dyn HistorySink>,
        clipboard_writer: Arc<dyn ClipboardSink>,
        input_paster: Arc<dyn InputPasteSink>,
        file_system: Arc<dyn FileSystem>,
    ) -> Self {
        Self {
            transcription_service,
            effects: LocalEffects::with_dependencies(
                history_repository,
                clipboard_writer,
                input_paster,
                file_system,
            ),
        }
    }

    pub(crate) async fn run_recording(
        &self,
        completed: CompletedRecording,
        mut settings: RecordingTranscriptionSettings,
        submission: RecordingSubmission,
    ) -> Result<RunCompletedRecordingTranscriptionResult, String> {
        let mut state = completed
            .transcription
            .try_lock()
            .map_err(|_| "Transcription is already running for this recording.")?;
        if state.discarded {
            return Err("The completed recording is no longer available.".into());
        }
        let recording = completed.recording;
        let attempted = state.attempted;
        let target = match submission {
            RecordingSubmission::RetryLocal => {
                let provider = state
                    .attempted_provider()
                    .ok_or("No transcript available for local retry.")?;
                let needs_retry = state.can_retry_local_steps();
                let cached = state
                    .completed
                    .get_mut(&provider)
                    .ok_or("No transcript available for local retry.")?;
                if needs_retry {
                    self.effects.finish_local_steps(
                        &history_entry_id(&recording.session_id, provider),
                        &cached.source_path,
                        &cached.settings,
                        &mut cached.result,
                    );
                }
                let result = cached.result.clone();
                state.retained_path = result.retained_audio_path.clone();
                return Ok(result);
            }
            RecordingSubmission::Transcribe { expected_provider } => {
                let provider = attempted
                    .map(|target| target.provider)
                    .or(settings.provider)
                    .ok_or("Choose a transcription provider in Settings.")?;
                if expected_provider != provider {
                    return Err(format!(
                        "This recording is set to use {}. Check the provider before transcribing.",
                        provider.label()
                    ));
                }
                match attempted {
                    Some(target) => target,
                    None => self
                        .transcription_service
                        .target(provider, settings.model)
                        .map_err(|error| error.to_string())?,
                }
            }
            RecordingSubmission::SwitchProvider { provider } => {
                if state.can_retry_local_steps() {
                    return Err(
                        "Finish saving the current transcript before changing providers.".into(),
                    );
                }
                if attempted.is_none_or(|target| target.provider == provider)
                    || settings.provider != Some(provider)
                {
                    return Err(
                        "Select a different transcription provider in Settings before switching."
                            .into(),
                    );
                }
                self.transcription_service
                    .target(provider, settings.model)
                    .map_err(|error| error.to_string())?
            }
        };

        if let Some(cached) = state.completed.get(&target.provider) {
            let result = cached.result.clone();
            state.attempted = Some(cached.target);
            return Ok(result);
        }

        let mut input = recording.audio_input;
        if let Some(path) = &state.retained_path {
            if input.path != *path {
                // A later transcription must not delete an explicitly retained original.
                settings.save_audio_files = true;
            }
            input.path = path.clone();
        }
        let source_path = input.path.clone();
        state.attempted = Some(target);
        let result = self
            .run(
                &history_entry_id(&recording.session_id, target.provider),
                target,
                input,
                &settings,
            )
            .await?;
        state.retained_path = result.retained_audio_path.clone();
        state.completed.insert(
            target.provider,
            CachedTranscription {
                target,
                result: result.clone(),
                settings,
                source_path,
            },
        );
        Ok(result)
    }

    async fn run(
        &self,
        history_id: &str,
        target: TranscriptionTarget,
        audio_input: AudioInput,
        settings: &RecordingTranscriptionSettings,
    ) -> Result<RunCompletedRecordingTranscriptionResult, String> {
        if !self.effects.is_file(&audio_input.path) {
            return Err(format!(
                "The completed recording is no longer available at {}.",
                audio_input.path.display()
            ));
        }

        let audio_path = audio_input.path.clone();
        let outcome = self
            .transcription_service
            .transcribe(
                target,
                audio_input,
                TranscriptionOptions {
                    language: settings.default_language.clone(),
                    ..Default::default()
                },
            )
            .await
            .map_err(|error| format!("Transcription failed: {error}"))?;

        Ok(self
            .effects
            .apply_outcome(history_id, &audio_path, settings, outcome)
            .await)
    }
}

fn history_entry_id(session_id: &str, provider: ProviderId) -> String {
    format!("{session_id}-{}", provider.as_str())
}
