use crate::app_settings::{read_settings, write_settings};
use crate::secret_store::SecretStoreService;
use crate::shortcut::{self, RecordingShortcutStatus, ShortcutService};
use crate::transcription::{ProviderDescriptor, ProviderId, TranscriptionService};
use std::collections::BTreeMap;
use tauri::{AppHandle, State};
use tauri_plugin_store::JsonValue;

#[tauri::command]
pub fn get_recording_shortcut_status(
    shortcut_service: State<'_, ShortcutService>,
) -> Result<RecordingShortcutStatus, String> {
    shortcut_service.status()
}

#[tauri::command]
pub fn apply_recording_shortcut(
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
    shortcut::apply_recording_shortcut(&app, shortcut_service.inner(), shortcut)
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
pub fn has_provider_api_key(
    provider: ProviderId,
    secret_store: State<'_, SecretStoreService>,
) -> Result<bool, String> {
    secret_store.has_provider_api_key(provider)
}

#[tauri::command]
pub fn clear_provider_api_key(
    provider: ProviderId,
    secret_store: State<'_, SecretStoreService>,
) -> Result<bool, String> {
    secret_store.clear_provider_api_key(provider)
}

#[tauri::command]
pub fn load_app_settings(app: AppHandle) -> Result<BTreeMap<&'static str, JsonValue>, String> {
    read_settings(&app)
}

#[tauri::command]
pub fn save_app_settings(
    app: AppHandle,
    settings: BTreeMap<String, JsonValue>,
) -> Result<(), String> {
    write_settings(&app, settings)
}
