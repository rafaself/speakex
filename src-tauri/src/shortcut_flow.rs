use crate::app_settings::{
    load_selected_microphone_name, load_transcription_settings, TranscriptionSettings,
};
use crate::history_database::HistoryDatabase;
use crate::history_repository::HistoryRepository;
use crate::manual_flow::{
    ManualTranscriptionFlow, ManualTranscriptionSettings, RecordingSubmission,
};
use crate::notifications;
use crate::recorder::{CompletedRecording, RecorderPhase, RecorderService};
use crate::secret_store::SecretStoreService;
use crate::transcription::{ProviderId, ProviderReadiness, TranscriptionService};
use crate::tray::{self, MAIN_WINDOW_LABEL};
use tauri::{AppHandle, Manager, Runtime};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ShortcutToggleAction {
    Start,
    Stop,
}

pub fn toggle_recording<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(recorder_service) = app.try_state::<RecorderService>() else {
        return Err("recorder service is unavailable for shortcut toggle".to_string());
    };

    let action = shortcut_toggle_action(
        recorder_service
            .snapshot()
            .map_err(|error| format!("failed to read recording status for shortcut: {error}"))?
            .phase,
    )
    .ok_or_else(|| "recording cannot be toggled while the recorder is transitioning".to_string())?;

    let result = match action {
        ShortcutToggleAction::Start => start_recording(app),
        ShortcutToggleAction::Stop => stop_recording(app),
    };
    let _ = tray::sync_recording_menu(app);

    result
}

fn start_recording<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(recorder_service) = app.try_state::<RecorderService>() else {
        return Err("recorder service is unavailable for shortcut start".to_string());
    };

    recorder_service
        .start(load_selected_microphone_name(app))
        .map(|_| ())
        .map_err(|error| format!("failed to start recording from shortcut: {error}"))
}

fn stop_recording<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(recorder_service) = app.try_state::<RecorderService>() else {
        return Err("recorder service is unavailable for shortcut stop".to_string());
    };

    let stopped_recording = recorder_service
        .stop()
        .map_err(|error| format!("failed to stop recording from shortcut: {error}"))?;

    let settings = load_transcription_settings(app)?;
    let Some(provider) = settings.provider else {
        return Ok(());
    };
    if !settings.paste_after_shortcut_recording || !is_main_window_inactive(app)? {
        return Ok(());
    }
    let completed = recorder_service.completed_recording(&stopped_recording.session_id)?;
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = transcribe_and_paste_shortcut_recording(
            app_handle.clone(),
            completed,
            settings,
            provider,
        )
        .await
        {
            notifications::notify_shortcut_transcription_failed(&app_handle);
            eprintln!("failed to finish shortcut transcription flow: {error}");
        }
    });

    Ok(())
}

fn is_main_window_inactive<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return Ok(true);
    };

    let is_visible = window
        .is_visible()
        .map_err(|error| format!("failed to read main window visibility: {error}"))?;

    if !is_visible {
        return Ok(true);
    }

    let is_focused = window
        .is_focused()
        .map_err(|error| format!("failed to read main window focus: {error}"))?;

    Ok(!is_focused)
}

async fn transcribe_and_paste_shortcut_recording<R: Runtime>(
    app: AppHandle<R>,
    completed: CompletedRecording,
    settings: TranscriptionSettings,
    provider: ProviderId,
) -> Result<(), String> {
    let secret_store = app.state::<SecretStoreService>().inner().clone();
    let transcription_service = app
        .try_state::<TranscriptionService>()
        .ok_or_else(|| "transcription service is unavailable".to_string())?
        .inner()
        .clone();
    let service = transcription_service.clone();
    let model = settings.model;
    let readiness = tauri::async_runtime::spawn_blocking(move || {
        service.readiness(provider, model, &secret_store)
    })
    .await
    .map_err(|_| "The transcription provider check stopped unexpectedly.")?
    .map_err(|error| error.to_string())?;
    match readiness {
        ProviderReadiness::Ready => {}
        ProviderReadiness::MissingApiKey => return Ok(()),
        ProviderReadiness::MissingLocalModel => {
            return Err("Install the selected local transcription model in Settings.".into());
        }
    }

    let history_database = app
        .try_state::<HistoryDatabase>()
        .ok_or_else(|| "history database is unavailable for shortcut transcription".to_string())?;
    let flow = ManualTranscriptionFlow::new(
        transcription_service,
        HistoryRepository::new(history_database.inner().clone()),
        app.clone(),
    );
    let result = flow
        .run_recording(
            completed,
            ManualTranscriptionSettings {
                provider: settings.provider,
                model: settings.model,
                default_language: settings.default_language,
                auto_copy: settings.auto_copy,
                save_audio_files: settings.save_audio_files,
                save_transcription_history: settings.save_transcription_history,
                paste_after_transcription: true,
            },
            RecordingSubmission::Transcribe {
                expected_provider: provider,
            },
        )
        .await?;

    if result.remote_cleanup_error.is_some() {
        notifications::notify_remote_cleanup_warning(&app, true);
    }

    if !result.pasted_to_active_input {
        if let Some(error) = result.paste_error {
            return Err(format!("automatic paste failed: {error}"));
        }

        if let Some(error) = result.clipboard_error {
            return Err(format!(
                "automatic paste could not write the transcript to the clipboard: {error}"
            ));
        }

        return Err("automatic paste did not complete after shortcut transcription".to_string());
    }

    if let Some(history_error) = result.history_error {
        eprintln!("shortcut transcription history warning: {history_error}");
    }

    if let Some(audio_delete_error) = result.audio_delete_error {
        eprintln!("shortcut transcription audio cleanup warning: {audio_delete_error}");
    }

    Ok(())
}

fn shortcut_toggle_action(phase: RecorderPhase) -> Option<ShortcutToggleAction> {
    match phase {
        RecorderPhase::Idle => Some(ShortcutToggleAction::Start),
        RecorderPhase::Recording => Some(ShortcutToggleAction::Stop),
        RecorderPhase::Starting | RecorderPhase::Stopping | RecorderPhase::Cancelling => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{shortcut_toggle_action, ShortcutToggleAction};
    use crate::recorder::RecorderPhase;

    #[test]
    fn shortcut_toggle_action_matches_recording_phase() {
        assert_eq!(
            shortcut_toggle_action(RecorderPhase::Idle),
            Some(ShortcutToggleAction::Start)
        );
        assert_eq!(
            shortcut_toggle_action(RecorderPhase::Recording),
            Some(ShortcutToggleAction::Stop)
        );

        for phase in [
            RecorderPhase::Starting,
            RecorderPhase::Stopping,
            RecorderPhase::Cancelling,
        ] {
            assert_eq!(shortcut_toggle_action(phase), None);
        }
    }
}
