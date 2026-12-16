use crate::app_settings::{
    load_transcription_settings, ExternalTranscriptDelivery, TranscriptionSettings,
};
use crate::live_preview::PreviewOutput;
use crate::notifications::{self, ShortcutHistoryWarning};
use crate::recorder::{CompletedRecording, RecorderPhase, RecorderService};
use crate::recording_control;
use crate::recording_monitor::{
    emit_shortcut_history_warning, notify_history_changed, notify_shortcut_transcription_finished,
    RecordingMonitor,
};
use crate::recording_transcription::{
    RecordingSubmission, RecordingTranscription, RecordingTranscriptionSettings,
};
use crate::secret_store::SecretStoreService;
use crate::shortcut::ShortcutService;
use crate::transcription::{ProviderId, ProviderReadiness, TranscriptionService};
#[cfg(target_os = "linux")]
use crate::{
    app_settings::auto_paste_enabled, wayland_dictation::DictationTarget,
    wayland_paste::WaylandPaste,
};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, Runtime};

pub(crate) struct ExternalRecording {
    session_id: String,
    settings: TranscriptionSettings,
    delivery: Delivery,
}

enum Delivery {
    Clipboard,
    NativePaste,
    #[cfg(target_os = "linux")]
    Wayland {
        target: Arc<Mutex<DictationTarget>>,
        permission_session: zbus::zvariant::OwnedObjectPath,
    },
    #[cfg(target_os = "linux")]
    WaylandPermissionMissing,
}

impl Delivery {
    fn capture<R: Runtime>(app: &AppHandle<R>, preference: ExternalTranscriptDelivery) -> Self {
        if preference == ExternalTranscriptDelivery::Clipboard {
            return Self::Clipboard;
        }
        #[cfg(target_os = "linux")]
        if crate::shortcut::uses_wayland_portal() {
            let Some(permission_session) = app.state::<WaylandPaste>().active_session() else {
                return Self::WaylandPermissionMissing;
            };
            if let Some(target) = DictationTarget::capture() {
                return Self::Wayland {
                    target: Arc::new(Mutex::new(target)),
                    permission_session,
                };
            }
            return Self::Clipboard;
        }
        let _ = app;
        Self::NativePaste
    }

    fn preview<R: Runtime>(&self, _app: &AppHandle<R>) -> Option<PreviewOutput> {
        #[cfg(target_os = "linux")]
        if let Self::Wayland {
            target,
            permission_session,
        } = self
        {
            let target = target.clone();
            let permission_session = permission_session.clone();
            let app = _app.clone();
            return Some(PreviewOutput::External(Arc::new(move |update| {
                if let Ok(mut target) = target.lock() {
                    if wayland_insertion_allowed(&app, &permission_session) {
                        target.preview(update);
                    } else {
                        target.stop();
                    }
                }
            })));
        }
        None
    }
}

#[cfg(target_os = "linux")]
fn wayland_insertion_allowed<R: Runtime>(
    app: &AppHandle<R>,
    permission_session: &zbus::zvariant::OwnedObjectPath,
) -> bool {
    app.state::<WaylandPaste>().active_session().as_ref() == Some(permission_session)
        && auto_paste_enabled(app).unwrap_or(false)
        && notifications::is_main_window_inactive(app).unwrap_or(false)
}

pub(crate) fn clear_external_recording<R: Runtime>(app: &AppHandle<R>, session_id: &str) {
    let _ = take_external_recording(app, session_id);
}

fn take_external_recording<R: Runtime>(
    app: &AppHandle<R>,
    session_id: &str,
) -> Option<ExternalRecording> {
    let shortcut = app.state::<ShortcutService>();
    let mut tracked = shortcut.external_recording.lock().ok()?;
    if tracked
        .as_ref()
        .is_some_and(|recording| recording.session_id == session_id)
    {
        tracked.take()
    } else {
        None
    }
}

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
    app.state::<RecordingMonitor>().wake();

    result
}

fn start_recording<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let result = (|| {
        let (settings, delivery) = if notifications::is_main_window_inactive(app)? {
            let settings = load_transcription_settings(app)?;
            let delivery = Delivery::capture(app, settings.external_transcript_delivery);
            (Some(settings), delivery)
        } else {
            (None, Delivery::Clipboard)
        };
        let session = if settings.is_some() {
            recording_control::start_with_preview_output(app, delivery.preview(app))
        } else {
            recording_control::start_with_preview(app, true)
        }
        .map_err(|error| format!("failed to start recording from shortcut: {error}"))?;
        #[cfg(target_os = "linux")]
        if matches!(delivery, Delivery::WaylandPermissionMissing) {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                app.state::<WaylandPaste>()
                    .restore_from_shortcut(&app)
                    .await;
            });
        }
        if let Ok(mut tracked) = app.state::<ShortcutService>().external_recording.lock() {
            *tracked = settings.map(|settings| ExternalRecording {
                session_id: session.id,
                settings,
                delivery,
            });
        }
        Ok(())
    })();
    if result.is_ok() {
        notifications::notify_shortcut_recording_started(app);
    } else {
        notifications::notify_shortcut_recording_start_failed(app);
    }
    result
}

fn stop_recording<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(recorder_service) = app.try_state::<RecorderService>() else {
        return Err("recorder service is unavailable for shortcut stop".to_string());
    };

    let stopped_recording = recorder_service
        .stop()
        .map_err(|error| format!("failed to stop recording from shortcut: {error}"))?;

    let Some(external) = take_external_recording(app, &stopped_recording.session_id) else {
        return Ok(());
    };
    let Some(provider) = external.settings.provider else {
        return Ok(());
    };
    let completed = recorder_service.completed_recording(&stopped_recording.session_id)?;
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) =
            transcribe_shortcut_recording(app_handle.clone(), completed, external, provider).await
        {
            notifications::notify_shortcut_transcription_failed(&app_handle);
            eprintln!("failed to finish shortcut transcription flow: {error}");
        }
        notify_shortcut_transcription_finished(&app_handle, stopped_recording.session_id);
    });

    Ok(())
}

async fn transcribe_shortcut_recording<R: Runtime>(
    app: AppHandle<R>,
    completed: CompletedRecording,
    external: ExternalRecording,
    provider: ProviderId,
) -> Result<(), String> {
    let ExternalRecording {
        session_id,
        settings,
        delivery,
    } = external;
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

    let flow = app
        .try_state::<RecordingTranscription>()
        .ok_or_else(|| "recording transcription workflow is unavailable".to_string())?;
    #[cfg(target_os = "linux")]
    let automatic_insertion =
        settings.external_transcript_delivery == ExternalTranscriptDelivery::Automatic;
    let result = flow
        .run_recording(
            completed,
            RecordingTranscriptionSettings {
                auto_copy: true,
                paste_after_transcription: matches!(&delivery, Delivery::NativePaste),
                ..settings.into()
            },
            RecordingSubmission::Transcribe {
                expected_provider: provider,
            },
        )
        .await?;

    if result.history_saved {
        notify_history_changed(&app);
    }

    if result.remote_cleanup_error.is_some() {
        notifications::notify_remote_cleanup_warning(&app, true);
    }

    let history_failed = result.history_error.is_some();
    if let Some(error) = &result.history_error {
        eprintln!("shortcut transcription history warning: {error}");
        let warning = ShortcutHistoryWarning::new(
            session_id.clone(),
            result.history_saved,
            result.copied_to_clipboard,
        );
        notifications::notify_shortcut_history_warning(&app, &warning);
        emit_shortcut_history_warning(&app, warning);
    }

    let inserted = result.pasted_to_active_input;
    #[cfg(target_os = "linux")]
    let inserted = if let Delivery::Wayland {
        target,
        permission_session,
    } = delivery
    {
        let handle = app.clone();
        let transcript = result.transcript.text.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if !wayland_insertion_allowed(&handle, &permission_session)
                || handle
                    .state::<RecorderService>()
                    .completed_recording(&session_id)
                    .is_err()
            {
                return false;
            }
            target
                .lock()
                .is_ok_and(|mut target| target.finish(&transcript))
        })
        .await
        .unwrap_or(false)
    } else {
        inserted
    };
    if let Some(error) = result.paste_error {
        eprintln!("Shortcut automatic paste failed: {error}");
    }
    if let Some(error) = result.clipboard_error {
        if !history_failed {
            return Err(format!("could not copy the shortcut transcript: {error}"));
        }
        eprintln!("could not copy the shortcut transcript: {error}");
    }
    if !history_failed && !inserted && result.copied_to_clipboard {
        #[cfg(target_os = "linux")]
        let needs_keyboard_access = crate::shortcut::uses_wayland_portal()
            && automatic_insertion
            && auto_paste_enabled(&app).unwrap_or(false)
            && app.state::<WaylandPaste>().active_session().is_none();
        #[cfg(not(target_os = "linux"))]
        let needs_keyboard_access = false;
        notifications::notify_shortcut_transcript_copied(&app, needs_keyboard_access);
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
