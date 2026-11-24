use crate::app_settings::{read_settings, write_settings};
use crate::secret_store::SecretStoreService;
use crate::shortcut::{self, RecordingShortcutStatus, ShortcutService};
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
pub fn save_gemini_api_key(
    api_key: String,
    secret_store_service: State<'_, SecretStoreService>,
) -> Result<(), String> {
    secret_store_service
        .save_gemini_api_key(&api_key)
        .map_err(|error| format!("failed to save Gemini API key: {error}"))
}

#[tauri::command]
pub fn has_gemini_api_key(
    secret_store_service: State<'_, SecretStoreService>,
) -> Result<bool, String> {
    secret_store_service
        .has_gemini_api_key()
        .map_err(|error| format!("failed to check Gemini API key: {error}"))
}

#[tauri::command]
pub fn clear_gemini_api_key(
    secret_store_service: State<'_, SecretStoreService>,
) -> Result<bool, String> {
    secret_store_service
        .clear_gemini_api_key()
        .map_err(|error| format!("failed to clear Gemini API key: {error}"))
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
