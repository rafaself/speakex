mod gemini;
mod local_whisper;
mod multipart;

use self::gemini::GeminiProvider;
pub(crate) use self::local_whisper::models::{ModelDownloadProgress, WhisperModels};
#[cfg(test)]
pub(crate) use self::local_whisper::models::{DEFAULT_WHISPER_MODEL, WHISPER_MODELS};
use self::local_whisper::LocalWhisperProvider;
#[cfg(test)]
pub(crate) use self::multipart::OPENROUTER_MODELS;
use self::multipart::{MultipartEndpoint, MultipartTranscriptionProvider};
use super::{ProviderId, TranscriptionProvider, TranscriptionService};
use crate::history_database::HistoryDatabase;
use crate::secret_store::SecretStoreService;
use std::sync::Arc;

pub(crate) fn register_providers(
    secrets: &SecretStoreService,
    database: HistoryDatabase,
    models: WhisperModels,
) -> TranscriptionService {
    let gemini = GeminiProvider::with_cleanup_recovery(secrets.clone(), database);
    gemini.schedule_cleanup_recovery();
    build_registry(secrets, gemini, models)
}

fn build_registry(
    secrets: &SecretStoreService,
    gemini: GeminiProvider,
    models: WhisperModels,
) -> TranscriptionService {
    let providers: [(ProviderId, Arc<dyn TranscriptionProvider>); 4] = [
        (
            ProviderId::LocalWhisper,
            Arc::new(LocalWhisperProvider::new(models)),
        ),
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
        WhisperModels::new(std::path::PathBuf::new()),
    )
}
