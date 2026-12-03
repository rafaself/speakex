use crate::app_settings::{read_settings, write_settings};
use crate::recorder::{RecorderPhase, RecorderService};
use crate::secret_store::SecretStoreService;
use crate::shortcut::{self, RecordingShortcutStatus, ShortcutService, ShortcutTestResult};
use crate::transcription::providers::{ModelDownloadProgress, WhisperModels};
use crate::transcription::{
    ProviderDescriptor, ProviderId, ProviderReadiness, TranscriptionService,
};
#[cfg(target_os = "linux")]
use crate::{app_settings::auto_paste_enabled, wayland_paste::WaylandPaste};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_store::JsonValue;

#[tauri::command]
pub fn get_recording_shortcut_status(
    shortcut_service: State<'_, ShortcutService>,
) -> Result<RecordingShortcutStatus, String> {
    shortcut_service.status()
}

#[tauri::command]
pub async fn test_recording_shortcut(
    app: AppHandle,
    window: WebviewWindow,
    result: Channel<ShortcutTestResult>,
) -> Result<(), String> {
    if window.label() != crate::tray::MAIN_WINDOW_LABEL {
        return Err("The shortcut test is only available in the main window.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let recorder = app.state::<RecorderService>();
        if recorder
            .snapshot()
            .map_err(|error| error.to_string())?
            .phase
            != RecorderPhase::Idle
        {
            return Err("Finish your recording before testing the shortcut.".into());
        }
        app.state::<ShortcutService>().begin_test()
    })
    .await
    .map_err(|_| "The shortcut test stopped unexpectedly.")?
    .map(|receiver| {
        tauri::async_runtime::spawn_blocking(move || {
            let outcome = receiver
                .recv_timeout(shortcut::SHORTCUT_TEST_TIMEOUT)
                .unwrap_or(ShortcutTestResult::TimedOut);
            let _ = result.send(outcome);
        });
    })
}

#[tauri::command]
pub fn cancel_recording_shortcut_test(
    window: WebviewWindow,
    shortcut_service: State<'_, ShortcutService>,
) {
    if window.label() == crate::tray::MAIN_WINDOW_LABEL {
        shortcut_service.cancel_test();
    }
}

#[tauri::command]
pub fn set_recording_shortcut_capture_active(
    active: bool,
    window: WebviewWindow,
    shortcut_service: State<'_, ShortcutService>,
) {
    if window.label() == crate::tray::MAIN_WINDOW_LABEL {
        shortcut_service.set_capture_active(active);
    }
}

#[tauri::command]
pub async fn apply_recording_shortcut(
    app: AppHandle,
    shortcut: Option<String>,
    shortcut_service: State<'_, ShortcutService>,
) -> Result<RecordingShortcutStatus, String> {
    if shortcut
        .as_ref()
        .is_some_and(|value| value.len() > 128 || value.chars().any(char::is_control))
    {
        return Err("Invalid recording shortcut.".into());
    }
    shortcut::apply_recording_shortcut(&app, shortcut_service.inner(), shortcut).await
}

#[tauri::command]
pub fn list_transcription_providers(
    service: State<'_, TranscriptionService>,
) -> Vec<ProviderDescriptor> {
    service.descriptors()
}

#[tauri::command]
pub fn save_provider_api_key(
    provider: ProviderId,
    api_key: String,
    secret_store: State<'_, SecretStoreService>,
) -> Result<(), String> {
    secret_store.save_provider_api_key(provider, &api_key)
}

#[tauri::command]
pub async fn get_transcription_provider_readiness(
    provider: ProviderId,
    model: Option<String>,
    service: State<'_, TranscriptionService>,
    secret_store: State<'_, SecretStoreService>,
) -> Result<ProviderReadiness, String> {
    let service = service.inner().clone();
    let secrets = secret_store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service
            .readiness(provider, model.as_deref(), &secrets)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| "The transcription provider check stopped unexpectedly.")?
}

#[tauri::command]
pub async fn install_whisper_model(
    model: String,
    progress: Channel<ModelDownloadProgress>,
    models: State<'_, WhisperModels>,
) -> Result<(), String> {
    let models = models.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        models.install(&model, |status| {
            let _ = progress.send(status);
        })
    })
    .await
    .map_err(|_| "The Whisper model download stopped unexpectedly.")?
}

#[tauri::command]
pub fn clear_provider_api_key(
    provider: ProviderId,
    secret_store: State<'_, SecretStoreService>,
) -> Result<bool, String> {
    secret_store.clear_provider_api_key(provider)
}

#[tauri::command]
pub fn load_app_settings(
    app: AppHandle,
    service: State<'_, TranscriptionService>,
) -> Result<BTreeMap<&'static str, JsonValue>, String> {
    read_settings(&app, service.inner())
}

#[tauri::command]
pub async fn save_app_settings(
    app: AppHandle,
    settings: BTreeMap<String, JsonValue>,
    service: State<'_, TranscriptionService>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let previous_paste_enabled = if shortcut::uses_wayland_portal() {
        Some(auto_paste_enabled(&app)?)
    } else {
        None
    };
    write_settings(&app, settings, service.inner())?;
    #[cfg(target_os = "linux")]
    if let Some(previous) = previous_paste_enabled {
        let enabled = auto_paste_enabled(&app)?;
        if enabled != previous {
            let paste = app.state::<WaylandPaste>();
            if enabled {
                paste.authorize(&app).await?;
            } else {
                paste.disable(&app).await;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AutoPastePermission {
    Native,
    #[cfg(target_os = "linux")]
    NeedsPermission,
    #[cfg(target_os = "linux")]
    Requesting,
    #[cfg(target_os = "linux")]
    Ready,
}

#[tauri::command]
pub async fn get_auto_paste_permission(
    #[allow(unused_variables)] app: AppHandle,
) -> AutoPastePermission {
    #[cfg(target_os = "linux")]
    if shortcut::uses_wayland_portal() {
        return app.state::<WaylandPaste>().permission().await;
    }
    AutoPastePermission::Native
}

#[tauri::command]
pub async fn request_auto_paste_permission(window: WebviewWindow) -> Result<(), String> {
    if window.label() != crate::tray::MAIN_WINDOW_LABEL {
        return Err("Auto-paste permission is only available in the main window.".into());
    }
    #[cfg(target_os = "linux")]
    if shortcut::uses_wayland_portal() {
        return window
            .state::<WaylandPaste>()
            .authorize(window.app_handle())
            .await;
    }
    Ok(())
}
