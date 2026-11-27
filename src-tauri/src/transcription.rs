pub(crate) mod providers;

use crate::secret_store::SecretStoreService;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Gemini,
    OpenAi,
    OpenRouter,
    #[serde(rename = "local-whisper")]
    LocalWhisper,
}

impl ProviderId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::LocalWhisper => "local-whisper",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::LocalWhisper => "Local Whisper",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderDescriptor {
    id: ProviderId,
    label: &'static str,
    default_model: &'static str,
    models: &'static [TranscriptionModel],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    language_hints: &'static [TranscriptionLanguage],
    setup: ProviderSetup,
}

impl ProviderDescriptor {
    fn from_provider(id: ProviderId, provider: &dyn TranscriptionProvider) -> Self {
        Self {
            id,
            label: id.label(),
            default_model: provider.default_model(),
            models: provider.models(),
            language_hints: provider.language_hints(),
            setup: if provider.capabilities().supports_local_execution {
                ProviderSetup::LocalModel
            } else {
                ProviderSetup::ApiKey
            },
        }
    }

    pub(crate) fn default_model(&self) -> &'static str {
        self.default_model
    }

    pub(crate) fn listed_model(&self, model: &str) -> Option<&'static str> {
        self.models
            .iter()
            .find(|entry| entry.id == model)
            .map(|entry| entry.id)
    }

    pub(crate) fn language_code(&self, code: &str) -> Option<&'static str> {
        self.language_hints
            .iter()
            .find(|language| language.code == code)
            .map(|language| language.code)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProviderSetup {
    ApiKey,
    LocalModel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProviderReadiness {
    Ready,
    MissingApiKey,
    MissingLocalModel,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionModel {
    pub id: &'static str,
    pub label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_size_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct TranscriptionLanguage {
    pub code: &'static str,
    pub name: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TranscriptionTarget {
    pub(crate) provider: ProviderId,
    pub(crate) model: &'static str,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioInput {
    pub path: PathBuf,
    pub mime_type: String,
    pub duration_ms: Option<u64>,
}

impl AudioInput {
    pub fn new(path: PathBuf, mime_type: impl Into<String>, duration_ms: Option<u64>) -> Self {
        Self {
            path,
            mime_type: mime_type.into(),
            duration_ms,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct TranscriptionOptions {
    pub language: Option<String>,
    pub prompt: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub text: String,
    pub provider: String,
    pub model: Option<String>,
    pub language: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptionOutcome {
    pub transcript: Transcript,
    pub remote_cleanup_error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub supports_language_hint: bool,
    pub supports_local_execution: bool,
    pub supports_timestamps: bool,
}

impl ProviderCapabilities {
    pub const fn new(
        supports_language_hint: bool,
        supports_local_execution: bool,
        supports_timestamps: bool,
    ) -> Self {
        Self {
            supports_language_hint,
            supports_local_execution,
            supports_timestamps,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionProviderError {
    pub message: String,
}

impl TranscriptionProviderError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for TranscriptionProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TranscriptionProviderError {}

impl From<String> for TranscriptionProviderError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

impl From<&str> for TranscriptionProviderError {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

#[async_trait::async_trait]
pub trait TranscriptionProvider: Send + Sync {
    async fn transcribe(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError>;

    fn name(&self) -> &'static str;
    fn default_model(&self) -> &'static str;
    fn models(&self) -> &'static [TranscriptionModel] {
        &[]
    }
    fn language_hints(&self) -> &'static [TranscriptionLanguage] {
        &[]
    }
    fn capabilities(&self) -> ProviderCapabilities;

    fn local_model_installed(&self, _model: &str) -> Result<bool, TranscriptionProviderError> {
        Ok(false)
    }
}

struct RegisteredProvider {
    implementation: Arc<dyn TranscriptionProvider>,
    descriptor: ProviderDescriptor,
}

#[derive(Clone)]
pub struct TranscriptionService {
    providers: Arc<BTreeMap<ProviderId, RegisteredProvider>>,
}

impl TranscriptionService {
    pub fn new(
        providers: impl IntoIterator<Item = (ProviderId, Arc<dyn TranscriptionProvider>)>,
    ) -> Self {
        let providers = providers
            .into_iter()
            .map(|(id, implementation)| {
                let descriptor = ProviderDescriptor::from_provider(id, implementation.as_ref());
                (
                    id,
                    RegisteredProvider {
                        implementation,
                        descriptor,
                    },
                )
            })
            .collect();
        Self {
            providers: Arc::new(providers),
        }
    }

    pub(crate) fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.providers
            .values()
            .map(|entry| entry.descriptor.clone())
            .collect()
    }

    pub(crate) fn descriptor(&self, id: ProviderId) -> Option<&ProviderDescriptor> {
        self.providers.get(&id).map(|entry| &entry.descriptor)
    }

    pub(crate) fn target(
        &self,
        id: ProviderId,
        preferred_model: Option<&str>,
    ) -> Result<TranscriptionTarget, TranscriptionProviderError> {
        let descriptor = &self.provider(id)?.descriptor;
        let model = match preferred_model {
            Some(model) if model != descriptor.default_model() => descriptor
                .listed_model(model)
                .ok_or_else(|| format!("Unsupported {} transcription model.", id.label()))?,
            _ => descriptor.default_model(),
        };
        Ok(TranscriptionTarget {
            provider: id,
            model,
        })
    }

    pub(crate) fn readiness(
        &self,
        id: ProviderId,
        preferred_model: Option<&str>,
        secrets: &SecretStoreService,
    ) -> Result<ProviderReadiness, TranscriptionProviderError> {
        let target = self.target(id, preferred_model)?;
        let provider = self.provider(id)?;
        if provider.descriptor.setup == ProviderSetup::LocalModel {
            return Ok(
                if provider
                    .implementation
                    .local_model_installed(target.model)?
                {
                    ProviderReadiness::Ready
                } else {
                    ProviderReadiness::MissingLocalModel
                },
            );
        }

        Ok(if secrets.has_provider_api_key(id)? {
            ProviderReadiness::Ready
        } else {
            ProviderReadiness::MissingApiKey
        })
    }

    pub(crate) async fn transcribe(
        &self,
        target: TranscriptionTarget,
        input: AudioInput,
        mut options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        options.model = Some(target.model.into());
        let mut outcome = self
            .provider(target.provider)?
            .implementation
            .transcribe(input, options)
            .await?;
        outcome.transcript.provider = target.provider.as_str().into();
        outcome.transcript.model = Some(target.model.into());
        Ok(outcome)
    }

    fn provider(&self, id: ProviderId) -> Result<&RegisteredProvider, TranscriptionProviderError> {
        self.providers
            .get(&id)
            .ok_or_else(|| format!("{} is unavailable.", id.label()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::providers::{DEFAULT_WHISPER_MODEL, WHISPER_MODELS};

    struct LocalModelFixture;

    #[async_trait::async_trait]
    impl TranscriptionProvider for LocalModelFixture {
        async fn transcribe(
            &self,
            _input: AudioInput,
            _options: TranscriptionOptions,
        ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
            unreachable!("checking readiness does not transcribe audio")
        }

        fn name(&self) -> &'static str {
            ProviderId::LocalWhisper.as_str()
        }

        fn default_model(&self) -> &'static str {
            DEFAULT_WHISPER_MODEL
        }

        fn models(&self) -> &'static [TranscriptionModel] {
            WHISPER_MODELS
        }

        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities::new(true, true, false)
        }

        fn local_model_installed(&self, model: &str) -> Result<bool, TranscriptionProviderError> {
            Ok(model == "tiny-q5_1")
        }
    }

    #[test]
    fn readiness_uses_the_selected_local_model_without_querying_the_keychain() {
        let id = ProviderId::LocalWhisper;
        let provider = Arc::new(LocalModelFixture) as Arc<dyn TranscriptionProvider>;
        let service = TranscriptionService::new([(id, provider)]);
        let secrets = SecretStoreService::new();

        let descriptor = &service.descriptors()[0];
        assert_eq!(descriptor.setup, ProviderSetup::LocalModel);
        let json = serde_json::to_value(descriptor).unwrap();
        assert_eq!(json["models"][0]["downloadSizeBytes"], 32_152_673);
        assert_eq!(json["models"][1]["downloadSizeBytes"], 59_707_625);
        assert_eq!(
            service.readiness(id, None, &secrets).unwrap(),
            ProviderReadiness::MissingLocalModel
        );
        assert_eq!(
            service.readiness(id, Some("tiny-q5_1"), &secrets).unwrap(),
            ProviderReadiness::Ready
        );
        assert!(service.readiness(id, Some("unknown"), &secrets).is_err());
    }
}
