use crate::multipart_transcription::OPENROUTER_MODELS;
use crate::transcription::ProviderId;
use serde::Deserialize;
use std::collections::BTreeMap;
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::{JsonValue, StoreExt};

pub const SETTINGS_STORE_PATH: &str = "settings.json";

const AUTO_COPY_KEY: &str = "auto_copy";
const PROVIDER_KEY: &str = "transcription_provider";
const OPENROUTER_MODEL_KEY: &str = "openrouter_model";
const DEFAULT_LANGUAGE_KEY: &str = "default_language";
const PASTE_AFTER_SHORTCUT_RECORDING_KEY: &str = "paste_after_shortcut_recording";
const SAVE_AUDIO_FILES_KEY: &str = "save_audio_files";
const SAVE_TRANSCRIPTION_HISTORY_KEY: &str = "save_transcription_history";
const SELECTED_MICROPHONE_KEY: &str = "selected_microphone";
const SHORTCUT_KEY: &str = "shortcut";

const SETTINGS_KEYS: [&str; 9] = [
    PROVIDER_KEY,
    OPENROUTER_MODEL_KEY,
    DEFAULT_LANGUAGE_KEY,
    SHORTCUT_KEY,
    PASTE_AFTER_SHORTCUT_RECORDING_KEY,
    AUTO_COPY_KEY,
    SAVE_AUDIO_FILES_KEY,
    SAVE_TRANSCRIPTION_HISTORY_KEY,
    SELECTED_MICROPHONE_KEY,
];

pub(crate) fn read_settings<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<BTreeMap<&'static str, JsonValue>, String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    Ok(SETTINGS_KEYS
        .into_iter()
        .filter_map(|key| {
            store.get(key).map(|value| {
                if (key == PROVIDER_KEY && !valid_provider_preference(&value))
                    || (key == OPENROUTER_MODEL_KEY && !valid_openrouter_model_preference(&value))
                {
                    (key, JsonValue::Null)
                } else {
                    (key, value)
                }
            })
        })
        .collect())
}

pub(crate) fn write_settings<R: Runtime>(
    app: &AppHandle<R>,
    settings: BTreeMap<String, JsonValue>,
) -> Result<(), String> {
    validate_settings(&settings)?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    for (key, value) in settings {
        store.set(key, value);
    }
    store.save().map_err(|_| "Unable to save settings.".into())
}

fn validate_settings(settings: &BTreeMap<String, JsonValue>) -> Result<(), String> {
    if settings.len() != SETTINGS_KEYS.len() {
        return Err("Invalid application settings.".into());
    }
    for (key, value) in settings {
        let valid = match key.as_str() {
            AUTO_COPY_KEY
            | SAVE_AUDIO_FILES_KEY
            | SAVE_TRANSCRIPTION_HISTORY_KEY
            | PASTE_AFTER_SHORTCUT_RECORDING_KEY => value.is_boolean(),
            PROVIDER_KEY => valid_provider_preference(value),
            OPENROUTER_MODEL_KEY => valid_openrouter_model_preference(value),
            DEFAULT_LANGUAGE_KEY => value.as_str().is_some_and(|text| text.len() <= 64),
            SELECTED_MICROPHONE_KEY => value.as_str().is_some_and(|text| text.len() <= 512),
            SHORTCUT_KEY => value.is_null() || value.as_str().is_some_and(|text| text.len() <= 128),
            _ => false,
        };
        if !valid {
            return Err("Invalid application settings.".into());
        }
    }
    Ok(())
}

fn valid_provider_preference(value: &JsonValue) -> bool {
    value.is_null() || ProviderId::deserialize(value).is_ok()
}

fn valid_openrouter_model_preference(value: &JsonValue) -> bool {
    value.is_null() || resolve_openrouter_model(value).is_some()
}

fn resolve_openrouter_model(value: &JsonValue) -> Option<&'static str> {
    let model = value.as_str()?;
    OPENROUTER_MODELS
        .iter()
        .find(|entry| entry.id == model)
        .map(|entry| entry.id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptionSettings {
    pub provider: Option<ProviderId>,
    pub model: Option<&'static str>,
    pub auto_copy: bool,
    pub save_transcription_history: bool,
    pub save_audio_files: bool,
    pub default_language: Option<String>,
    pub paste_after_shortcut_recording: bool,
}

pub fn load_transcription_settings<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<TranscriptionSettings, String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|error| format!("failed to open settings store: {error}"))?;

    let auto_copy = store
        .get(AUTO_COPY_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(true);
    let save_audio_files = store
        .get(SAVE_AUDIO_FILES_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let save_transcription_history = store
        .get(SAVE_TRANSCRIPTION_HISTORY_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let paste_after_shortcut_recording = store
        .get(PASTE_AFTER_SHORTCUT_RECORDING_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let default_language = normalize_optional_string(
        store
            .get(DEFAULT_LANGUAGE_KEY)
            .as_ref()
            .and_then(|value| value.as_str()),
    )
    .filter(|value| value != "auto");

    let provider = store
        .get(PROVIDER_KEY)
        .and_then(|value| ProviderId::deserialize(value).ok());
    let model = if provider == Some(ProviderId::OpenRouter) {
        store
            .get(OPENROUTER_MODEL_KEY)
            .as_ref()
            .and_then(resolve_openrouter_model)
    } else {
        None
    };

    Ok(TranscriptionSettings {
        provider,
        model,
        auto_copy,
        save_transcription_history,
        save_audio_files,
        default_language,
        paste_after_shortcut_recording,
    })
}

pub fn load_selected_microphone_name<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    app.store(SETTINGS_STORE_PATH).ok().and_then(|store| {
        normalize_optional_string(
            store
                .get(SELECTED_MICROPHONE_KEY)
                .as_ref()
                .and_then(|value| value.as_str()),
        )
        .filter(|value| value != "default")
    })
}

pub fn load_recording_shortcut<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|error| format!("failed to open settings store: {error}"))?;

    Ok(normalize_optional_string(
        store
            .get(SHORTCUT_KEY)
            .as_ref()
            .and_then(|value| value.as_str()),
    ))
}

fn normalize_optional_string(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openrouter_model_preference_only_accepts_catalog_models() {
        assert!(valid_openrouter_model_preference(&JsonValue::Null));
        assert_eq!(
            resolve_openrouter_model(&JsonValue::from("google/gemini-3.5-transcribe")),
            Some("google/gemini-3.5-transcribe")
        );
        assert!(!valid_openrouter_model_preference(&JsonValue::from(
            "gpt-transcribe"
        )));
        assert!(!valid_openrouter_model_preference(&JsonValue::from(123)));
    }
}
