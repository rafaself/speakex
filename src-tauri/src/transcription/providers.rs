// Deferred providers stay covered by their unit tests outside the MVP runtime.
#[cfg(test)]
mod gemini;
mod local_whisper;
#[cfg(test)]
mod multipart;

#[cfg(test)]
use self::gemini::GeminiProvider;
pub(crate) use self::local_whisper::models::{ModelDownloadProgress, WhisperModels};
#[cfg(test)]
pub(crate) use self::local_whisper::models::{DEFAULT_WHISPER_MODEL, WHISPER_MODELS};
pub(crate) use self::local_whisper::LocalWhisperProvider;
#[cfg(test)]
pub(crate) use self::multipart::OPENROUTER_MODELS;
#[cfg(test)]
use self::multipart::{MultipartEndpoint, MultipartTranscriptionProvider};
use super::{ProviderId, TranscriptionProvider, TranscriptionService};
#[cfg(test)]
use crate::history_database::HistoryDatabase;
#[cfg(test)]
use crate::secret_store::SecretStoreService;
use std::sync::Arc;

pub(crate) fn register_local_provider(whisper: LocalWhisperProvider) -> TranscriptionService {
    TranscriptionService::new([(
        ProviderId::LocalWhisper,
        Arc::new(whisper) as Arc<dyn TranscriptionProvider>,
    )])
}

#[cfg(test)]
fn build_registry(
    secrets: &SecretStoreService,
    gemini: GeminiProvider,
    whisper: LocalWhisperProvider,
) -> TranscriptionService {
    let providers: [(ProviderId, Arc<dyn TranscriptionProvider>); 4] = [
        (ProviderId::LocalWhisper, Arc::new(whisper)),
        (ProviderId::Gemini, Arc::new(gemini)),
        (
            ProviderId::OpenAi,
            Arc::new(MultipartTranscriptionProvider::new(
                MultipartEndpoint::OpenAi,
                secrets.clone(),
            )),
        ),
        (
            ProviderId::OpenRouter,
            Arc::new(MultipartTranscriptionProvider::new(
                MultipartEndpoint::OpenRouter,
                secrets.clone(),
            )),
        ),
    ];
    TranscriptionService::new(providers)
}

#[cfg(test)]
pub(crate) fn test_registry() -> TranscriptionService {
    let secrets = SecretStoreService::new();
    let database = HistoryDatabase::from_path(std::path::PathBuf::new());
    let gemini = GeminiProvider::with_cleanup_recovery(secrets.clone(), database);
    build_registry(
        &secrets,
        gemini,
        LocalWhisperProvider::new(WhisperModels::new(std::path::PathBuf::new())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_registry_only_exposes_local_transcription() {
        let registry = register_local_provider(LocalWhisperProvider::new(WhisperModels::new(
            std::path::PathBuf::new(),
        )));
        assert_eq!(registry.descriptors().len(), 1);
        assert!(registry.descriptor(ProviderId::LocalWhisper).is_some());
        for deferred in [
            ProviderId::Gemini,
            ProviderId::OpenAi,
            ProviderId::OpenRouter,
        ] {
            assert!(registry.target(deferred, None).is_err());
        }
    }
}
