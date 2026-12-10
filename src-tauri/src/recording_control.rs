use crate::app_settings::{
    load_recording_limit, load_selected_microphone_name, load_transcription_settings,
};
use crate::live_preview::{LivePreview, PreviewOutput};
use crate::recorder::{ActiveRecordingSession, RecorderService};
use crate::recording_monitor::emit_live_preview;
use crate::secret_store::SecretStoreService;
use crate::transcription::providers::LocalWhisperProvider;
use crate::transcription::{ProviderId, ProviderReadiness, TranscriptionService};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartRecordingError {
    kind: StartRecordingErrorKind,
    message: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum StartRecordingErrorKind {
    ProviderSetup,
    Capture,
}

impl StartRecordingError {
    pub(crate) fn needs_provider_setup(&self) -> bool {
        self.kind == StartRecordingErrorKind::ProviderSetup
    }

    fn setup(message: impl Into<String>) -> Self {
        Self {
            kind: StartRecordingErrorKind::ProviderSetup,
            message: message.into(),
        }
    }

    pub(crate) fn capture(message: impl Into<String>) -> Self {
        Self {
            kind: StartRecordingErrorKind::Capture,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for StartRecordingError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

pub(crate) fn start<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<ActiveRecordingSession, StartRecordingError> {
    start_with_preview_output(app, None)
}

pub(crate) fn start_with_preview<R: Runtime>(
    app: &AppHandle<R>,
    preview_requested: bool,
) -> Result<ActiveRecordingSession, StartRecordingError> {
    let output = preview_requested.then(|| {
        let handle = app.clone();
        PreviewOutput::Recorder(Arc::new(move |update| emit_live_preview(&handle, update)))
    });
    start_with_preview_output(app, output)
}

pub(crate) fn start_with_preview_output<R: Runtime>(
    app: &AppHandle<R>,
    output: Option<PreviewOutput>,
) -> Result<ActiveRecordingSession, StartRecordingError> {
    let settings = load_transcription_settings(app).map_err(StartRecordingError::setup)?;
    require_ready_provider(settings.provider, |provider| {
        app.state::<TranscriptionService>()
            .readiness(provider, settings.model, &app.state::<SecretStoreService>())
            .map_err(|error| error.to_string())
    })?;
    let microphone = load_selected_microphone_name(app);
    let recorder = app.state::<RecorderService>();
    let preview = output
        .filter(|_| settings.provider == Some(ProviderId::LocalWhisper))
        .map(|output| LivePreview {
            whisper: app.state::<LocalWhisperProvider>().inner().clone(),
            model: settings.model,
            language: settings.default_language,
            output,
        });
    let max_duration = load_recording_limit(app).map_err(StartRecordingError::capture)?;
    recorder
        .start_with_limit(microphone, preview, max_duration)
        .map_err(|error| {
            StartRecordingError::capture(format!("failed to start recording: {error}"))
        })
}

fn require_ready_provider(
    provider: Option<ProviderId>,
    check: impl FnOnce(ProviderId) -> Result<ProviderReadiness, String>,
) -> Result<(), StartRecordingError> {
    let provider = provider.ok_or_else(|| {
        StartRecordingError::setup("Choose a transcription provider before recording.")
    })?;
    match check(provider).map_err(StartRecordingError::setup)? {
        ProviderReadiness::Ready => Ok(()),
        ProviderReadiness::MissingApiKey => Err(StartRecordingError::setup(format!(
            "Configure {} before recording.",
            provider.label()
        ))),
        ProviderReadiness::MissingLocalModel => Err(StartRecordingError::setup(
            "Install the selected Whisper model before recording.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_requires_the_selected_provider_to_be_ready() {
        assert_eq!(
            require_ready_provider(None, |_| unreachable!())
                .unwrap_err()
                .kind,
            StartRecordingErrorKind::ProviderSetup
        );
        for (provider, readiness) in [
            (ProviderId::OpenAi, ProviderReadiness::MissingApiKey),
            (
                ProviderId::LocalWhisper,
                ProviderReadiness::MissingLocalModel,
            ),
        ] {
            let error = require_ready_provider(Some(provider), |selected| {
                assert_eq!(selected, provider);
                Ok(readiness)
            })
            .unwrap_err();
            assert_eq!(error.kind, StartRecordingErrorKind::ProviderSetup);
        }
        assert!(
            require_ready_provider(Some(ProviderId::LocalWhisper), |_| Ok(
                ProviderReadiness::Ready
            ))
            .is_ok()
        );
    }
}
