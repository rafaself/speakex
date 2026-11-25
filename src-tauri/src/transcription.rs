use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Gemini,
    OpenAi,
    OpenRouter,
}

impl ProviderId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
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
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct TranscriptionModel {
    pub id: &'static str,
    pub label: &'static str,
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
    fn capabilities(&self) -> ProviderCapabilities;
}

#[derive(Clone)]
pub struct TranscriptionService {
    providers: Arc<BTreeMap<ProviderId, Arc<dyn TranscriptionProvider>>>,
}

impl TranscriptionService {
    pub fn new(
        providers: impl IntoIterator<Item = (ProviderId, Arc<dyn TranscriptionProvider>)>,
    ) -> Self {
        Self {
            providers: Arc::new(providers.into_iter().collect()),
        }
    }

    pub(crate) fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.providers
            .iter()
            .map(|(&id, provider)| ProviderDescriptor {
                id,
                label: id.label(),
                default_model: provider.default_model(),
                models: provider.models(),
            })
            .collect()
    }

    pub(crate) fn target(
        &self,
        id: ProviderId,
        preferred_model: Option<&str>,
    ) -> Result<TranscriptionTarget, TranscriptionProviderError> {
        let provider = self.provider(id)?;
        let model = match preferred_model {
            Some(model) if model != provider.default_model() => provider
                .models()
                .iter()
                .find(|entry| entry.id == model)
                .map(|entry| entry.id)
                .ok_or_else(|| format!("Unsupported {} transcription model.", id.label()))?,
            _ => provider.default_model(),
        };
        Ok(TranscriptionTarget {
            provider: id,
            model,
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
            .transcribe(input, options)
            .await?;
        outcome.transcript.provider = target.provider.as_str().into();
        outcome.transcript.model = Some(target.model.into());
        Ok(outcome)
    }

    fn provider(
        &self,
        id: ProviderId,
    ) -> Result<&Arc<dyn TranscriptionProvider>, TranscriptionProviderError> {
        self.providers
            .get(&id)
            .ok_or_else(|| format!("{} is unavailable.", id.label()).into())
    }
}
