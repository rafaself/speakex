use crate::recorder::{DEFAULT_RECORDING_LIMIT_MINUTES, RECORDING_LIMIT_MINUTES};
use crate::transcription::{ProviderDescriptor, ProviderId, TranscriptionService};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_store::{JsonValue, StoreExt};

pub const SETTINGS_STORE_PATH: &str = "settings.json";

const AUTO_COPY_KEY: &str = "auto_copy";
const PROVIDER_KEY: &str = "transcription_provider";
const OPENROUTER_MODEL_KEY: &str = "openrouter_model";
const WHISPER_MODEL_KEY: &str = "whisper_model";
const DEFAULT_LANGUAGE_KEY: &str = "default_language";
const WHISPER_LANGUAGE_KEY: &str = "whisper_language";
const AUTO_LANGUAGE: &str = "auto";
const EXTERNAL_TRANSCRIPT_DELIVERY_KEY: &str = "external_transcript_delivery";
#[cfg(target_os = "linux")]
const WAYLAND_PASTE_TOKEN_KEY: &str = "wayland_paste_restore_token";
const SAVE_AUDIO_FILES_KEY: &str = "save_audio_files";
const SAVE_TRANSCRIPTION_HISTORY_KEY: &str = "save_transcription_history";
const SELECTED_MICROPHONE_KEY: &str = "selected_microphone";
const RECORDING_LIMIT_MINUTES_KEY: &str = "recording_limit_minutes";
const SHORTCUT_KEY: &str = "shortcut";

// Keep settings reads and history inserts from seeing tentative preference changes.
static SETTINGS_WRITE: Mutex<()> = Mutex::new(());

const SETTINGS_KEYS: [&str; 12] = [
    PROVIDER_KEY,
    OPENROUTER_MODEL_KEY,
    WHISPER_MODEL_KEY,
    DEFAULT_LANGUAGE_KEY,
    WHISPER_LANGUAGE_KEY,
    SHORTCUT_KEY,
    EXTERNAL_TRANSCRIPT_DELIVERY_KEY,
    AUTO_COPY_KEY,
    SAVE_AUDIO_FILES_KEY,
    SAVE_TRANSCRIPTION_HISTORY_KEY,
    SELECTED_MICROPHONE_KEY,
    RECORDING_LIMIT_MINUTES_KEY,
];

pub(crate) fn read_settings<R: Runtime>(
    app: &AppHandle<R>,
    registry: &TranscriptionService,
) -> Result<BTreeMap<&'static str, JsonValue>, String> {
    let _guard = SETTINGS_WRITE
        .lock()
        .map_err(|_| "Settings are unavailable.")?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    Ok(SETTINGS_KEYS
        .into_iter()
        .filter_map(|key| {
            if key == PROVIDER_KEY {
                return Some((key, JsonValue::from(ProviderId::LocalWhisper.as_str())));
            }
            if key == RECORDING_LIMIT_MINUTES_KEY {
                let minutes = resolved_recording_limit(store.get(key).as_ref());
                return Some((key, JsonValue::from(minutes)));
            }
            store.get(key).map(|value| {
                if key == WHISPER_LANGUAGE_KEY && !valid_whisper_language(registry, &value) {
                    return (key, JsonValue::from(AUTO_LANGUAGE));
                }
                if model_catalog_for_key(registry, key)
                    .is_some_and(|catalog| !valid_model_preference(&value, catalog))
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
    registry: &TranscriptionService,
) -> Result<(), String> {
    validate_settings(&settings, registry)?;
    let _guard = SETTINGS_WRITE
        .lock()
        .map_err(|_| "Settings are unavailable.")?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    let previous_settings = SETTINGS_KEYS.map(|key| (key, store.get(key)));
    for (key, value) in settings {
        store.set(key, value);
    }
    if store.save().is_err() {
        // The store keeps in-memory changes even if the disk write fails.
        for (key, value) in previous_settings {
            if let Some(value) = value {
                store.set(key, value);
            } else {
                store.delete(key);
            }
        }
        return Err("Unable to save settings.".into());
    }
    Ok(())
}

pub(crate) fn save_history_if_enabled<R: Runtime>(
    app: &AppHandle<R>,
    save: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let _guard = SETTINGS_WRITE
        .lock()
        .map_err(|_| "Settings are unavailable.")?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    let enabled = store
        .get(SAVE_TRANSCRIPTION_HISTORY_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if enabled {
        save()?;
    }
    Ok(enabled)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ExternalTranscriptDelivery {
    #[default]
    Automatic,
    Clipboard,
}

fn external_delivery(value: Option<&JsonValue>) -> ExternalTranscriptDelivery {
    match value {
        None => ExternalTranscriptDelivery::default(),
        Some(value) => ExternalTranscriptDelivery::deserialize(value)
            .unwrap_or(ExternalTranscriptDelivery::Clipboard),
    }
}

pub(crate) fn auto_paste_enabled<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    Ok(
        external_delivery(store.get(EXTERNAL_TRANSCRIPT_DELIVERY_KEY).as_ref())
            == ExternalTranscriptDelivery::Automatic,
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn load_wayland_paste_token<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    app.store(SETTINGS_STORE_PATH)
        .ok()?
        .get(WAYLAND_PASTE_TOKEN_KEY)?
        .as_str()
        .map(str::to_owned)
}

#[cfg(target_os = "linux")]
pub(crate) fn save_wayland_paste_token<R: Runtime>(
    app: &AppHandle<R>,
    token: Option<String>,
) -> Result<(), String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    match token {
        Some(token) => store.set(WAYLAND_PASTE_TOKEN_KEY, token),
        None if !store.delete(WAYLAND_PASTE_TOKEN_KEY) => return Ok(()),
        None => {}
    }
    store
        .save()
        .map_err(|_| "Unable to save Wayland permission settings.".into())
}

fn validate_settings(
    settings: &BTreeMap<String, JsonValue>,
    registry: &TranscriptionService,
) -> Result<(), String> {
    if settings.len() != SETTINGS_KEYS.len() {
        return Err("Invalid application settings.".into());
    }
    for (key, value) in settings {
        let valid = match key.as_str() {
            AUTO_COPY_KEY | SAVE_AUDIO_FILES_KEY | SAVE_TRANSCRIPTION_HISTORY_KEY => {
                value.is_boolean()
            }
            EXTERNAL_TRANSCRIPT_DELIVERY_KEY => {
                ExternalTranscriptDelivery::deserialize(value).is_ok()
            }
            PROVIDER_KEY => value.as_str() == Some(ProviderId::LocalWhisper.as_str()),
            OPENROUTER_MODEL_KEY => {
                value.is_null() || value.as_str().is_some_and(|text| text.len() <= 128)
            }
            WHISPER_MODEL_KEY => model_catalog_for_key(registry, key)
                .is_some_and(|catalog| valid_model_preference(value, catalog)),
            DEFAULT_LANGUAGE_KEY => value.as_str().is_some_and(|text| text.len() <= 64),
            WHISPER_LANGUAGE_KEY => valid_whisper_language(registry, value),
            SELECTED_MICROPHONE_KEY => value.as_str().is_some_and(|text| text.len() <= 512),
            RECORDING_LIMIT_MINUTES_KEY => recording_limit_minutes(value).is_some(),
            SHORTCUT_KEY => value.is_null() || value.as_str().is_some_and(|text| text.len() <= 128),
            _ => false,
        };
        if !valid {
            return Err("Invalid application settings.".into());
        }
    }
    Ok(())
}

fn recording_limit_minutes(value: &JsonValue) -> Option<u64> {
    value
        .as_u64()
        .filter(|minutes| RECORDING_LIMIT_MINUTES.contains(minutes))
}

fn resolved_recording_limit(value: Option<&JsonValue>) -> u64 {
    value
        .and_then(recording_limit_minutes)
        .unwrap_or(DEFAULT_RECORDING_LIMIT_MINUTES)
}

pub(crate) fn load_recording_limit<R: Runtime>(app: &AppHandle<R>) -> Result<Duration, String> {
    let _guard = SETTINGS_WRITE
        .lock()
        .map_err(|_| "Settings are unavailable.")?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    let minutes = resolved_recording_limit(store.get(RECORDING_LIMIT_MINUTES_KEY).as_ref());
    Ok(Duration::from_secs(minutes * 60))
}

fn whisper_language(registry: &TranscriptionService, code: &str) -> Option<&'static str> {
    registry
        .descriptor(ProviderId::LocalWhisper)?
        .language_code(code)
}

fn valid_whisper_language(registry: &TranscriptionService, value: &JsonValue) -> bool {
    value
        .as_str()
        .is_some_and(|code| code == AUTO_LANGUAGE || whisper_language(registry, code).is_some())
}

fn model_catalog_for_key<'a>(
    registry: &'a TranscriptionService,
    key: &str,
) -> Option<&'a ProviderDescriptor> {
    let provider = match key {
        OPENROUTER_MODEL_KEY => ProviderId::OpenRouter,
        WHISPER_MODEL_KEY => ProviderId::LocalWhisper,
        _ => return None,
    };
    registry.descriptor(provider)
}

fn valid_model_preference(value: &JsonValue, catalog: &ProviderDescriptor) -> bool {
    value.is_null() || resolve_model(value, catalog).is_some()
}

fn resolve_model(value: &JsonValue, catalog: &ProviderDescriptor) -> Option<&'static str> {
    catalog.listed_model(value.as_str()?)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptionSettings {
    pub provider: Option<ProviderId>,
    pub model: Option<&'static str>,
    pub auto_copy: bool,
    pub save_audio_files: bool,
    pub default_language: Option<String>,
    pub(crate) external_transcript_delivery: ExternalTranscriptDelivery,
}

pub fn load_transcription_settings<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<TranscriptionSettings, String> {
    let registry = app
        .try_state::<TranscriptionService>()
        .ok_or_else(|| "The transcription provider registry is unavailable.".to_string())?;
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
    let external_transcript_delivery =
        external_delivery(store.get(EXTERNAL_TRANSCRIPT_DELIVERY_KEY).as_ref());
    let default_language = store
        .get(WHISPER_LANGUAGE_KEY)
        .and_then(|value| whisper_language(&registry, value.as_str()?))
        .map(str::to_owned);
    let model = registry
        .descriptor(ProviderId::LocalWhisper)
        .map(|catalog| {
            store
                .get(WHISPER_MODEL_KEY)
                .and_then(|value| resolve_model(&value, catalog))
                .unwrap_or_else(|| catalog.default_model())
        });

    Ok(TranscriptionSettings {
        provider: Some(ProviderId::LocalWhisper),
        model,
        auto_copy,
        save_audio_files,
        default_language,
        external_transcript_delivery,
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

#[cfg(target_os = "linux")]
const WAYLAND_SHORTCUT_ENABLED_KEY: &str = "wayland_shortcut_enabled";

#[cfg(target_os = "linux")]
pub(crate) fn wayland_shortcut_enabled<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    Ok(store
        .get(WAYLAND_SHORTCUT_ENABLED_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false))
}

#[cfg(target_os = "linux")]
pub(crate) fn set_wayland_shortcut_enabled<R: Runtime>(
    app: &AppHandle<R>,
    enabled: bool,
) -> Result<(), String> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .map_err(|_| "Unable to open settings.")?;
    store.set(WAYLAND_SHORTCUT_ENABLED_KEY, JsonValue::from(enabled));
    store
        .save()
        .map_err(|_| "Unable to save the global shortcut setting.".into())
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
    use crate::transcription::providers::test_registry;

    fn local_settings() -> BTreeMap<String, JsonValue> {
        BTreeMap::from([
            (PROVIDER_KEY.to_owned(), JsonValue::from("local-whisper")),
            (OPENROUTER_MODEL_KEY.to_owned(), JsonValue::Null),
            (WHISPER_MODEL_KEY.to_owned(), JsonValue::from("tiny-q5_1")),
            (
                DEFAULT_LANGUAGE_KEY.to_owned(),
                JsonValue::from(AUTO_LANGUAGE),
            ),
            (WHISPER_LANGUAGE_KEY.to_owned(), JsonValue::from("ja")),
            (SHORTCUT_KEY.to_owned(), JsonValue::Null),
            (
                EXTERNAL_TRANSCRIPT_DELIVERY_KEY.to_owned(),
                JsonValue::from("automatic"),
            ),
            (AUTO_COPY_KEY.to_owned(), JsonValue::Bool(true)),
            (SAVE_AUDIO_FILES_KEY.to_owned(), JsonValue::Bool(true)),
            (
                SAVE_TRANSCRIPTION_HISTORY_KEY.to_owned(),
                JsonValue::Bool(true),
            ),
            (
                SELECTED_MICROPHONE_KEY.to_owned(),
                JsonValue::from("default"),
            ),
            (
                RECORDING_LIMIT_MINUTES_KEY.to_owned(),
                JsonValue::from(DEFAULT_RECORDING_LIMIT_MINUTES),
            ),
        ])
    }

    #[test]
    fn recording_limit_defaults_when_missing_and_accepts_only_supported_minutes() {
        let registry = test_registry();
        let mut settings = local_settings();
        settings.remove(RECORDING_LIMIT_MINUTES_KEY);
        assert_eq!(resolved_recording_limit(None), 15);
        assert!(validate_settings(&settings, &registry).is_err());
        for minutes in [5_u64, 10, 15, 30, 60] {
            let value = JsonValue::from(minutes);
            assert_eq!(resolved_recording_limit(Some(&value)), minutes);
            settings.insert(RECORDING_LIMIT_MINUTES_KEY.to_owned(), value);
            assert!(validate_settings(&settings, &registry).is_ok());
        }
        for invalid in [
            JsonValue::Null,
            JsonValue::Bool(true),
            JsonValue::from("30"),
            JsonValue::from(-5),
            JsonValue::from(0),
            JsonValue::from(4),
            JsonValue::from(20),
            JsonValue::from(61),
            JsonValue::from(30.5),
        ] {
            assert_eq!(resolved_recording_limit(Some(&invalid)), 15);
            settings.insert(RECORDING_LIMIT_MINUTES_KEY.to_owned(), invalid);
            assert!(validate_settings(&settings, &registry).is_err());
        }
    }

    #[test]
    fn whisper_language_preference_rejects_codes_outside_the_model_catalog() {
        let registry = test_registry();
        assert!(valid_whisper_language(&registry, &JsonValue::from("ja")));
        assert!(valid_whisper_language(
            &registry,
            &JsonValue::from(AUTO_LANGUAGE)
        ));
        for value in [
            JsonValue::from("yue"),
            JsonValue::from("zz"),
            JsonValue::Null,
        ] {
            assert!(!valid_whisper_language(&registry, &value));
        }
    }

    #[test]
    fn only_local_whisper_is_accepted_for_new_provider_preferences() {
        let registry = crate::transcription::providers::register_local_provider(
            crate::transcription::providers::LocalWhisperProvider::new(
                crate::transcription::providers::WhisperModels::new(std::path::PathBuf::new()),
            ),
        );
        let mut settings = local_settings();
        assert!(validate_settings(&settings, &registry).is_ok());
        for deferred in [
            JsonValue::Null,
            JsonValue::from("openrouter"),
            JsonValue::from("gemini"),
            JsonValue::from("openai"),
        ] {
            settings.insert(PROVIDER_KEY.to_owned(), deferred);
            assert!(validate_settings(&settings, &registry).is_err());
        }
    }

    #[test]
    fn openrouter_model_preference_only_accepts_catalog_models() {
        let registry = test_registry();
        let catalog = model_catalog_for_key(&registry, OPENROUTER_MODEL_KEY).unwrap();
        assert!(valid_model_preference(&JsonValue::Null, catalog));
        assert_eq!(
            resolve_model(&JsonValue::from("google/gemini-3.5-transcribe"), catalog),
            Some("google/gemini-3.5-transcribe")
        );
        assert!(!valid_model_preference(
            &JsonValue::from("gpt-transcribe"),
            catalog
        ));
        assert!(!valid_model_preference(&JsonValue::from(123), catalog));
    }

    #[test]
    fn whisper_model_preference_only_accepts_catalog_models() {
        let registry = test_registry();
        let catalog = model_catalog_for_key(&registry, WHISPER_MODEL_KEY).unwrap();
        assert!(valid_model_preference(&JsonValue::Null, catalog));
        assert_eq!(
            resolve_model(&JsonValue::from("base-q5_1"), catalog),
            Some("base-q5_1")
        );
        for invalid in [
            "tiny.en-q5_1",
            "google/gemini-3.5-transcribe",
            "../base-q5_1",
        ] {
            assert!(!valid_model_preference(&JsonValue::from(invalid), catalog));
        }
    }

    #[test]
    fn settings_accept_the_model_and_language_choices_exposed_to_the_ui() {
        let registry = test_registry();

        for key in [OPENROUTER_MODEL_KEY, WHISPER_MODEL_KEY] {
            let catalog = model_catalog_for_key(&registry, key).unwrap();
            let descriptor = serde_json::to_value(catalog).unwrap();
            for model in descriptor["models"].as_array().unwrap() {
                assert!(valid_model_preference(&model["id"], catalog));
            }
        }

        let whisper = registry.descriptor(ProviderId::LocalWhisper).unwrap();
        let descriptor = serde_json::to_value(whisper).unwrap();
        for hint in descriptor["languageHints"].as_array().unwrap() {
            assert!(valid_whisper_language(&registry, &hint["code"]));
        }
    }
}
