mod cleanup;
mod transport;

use crate::history_database::HistoryDatabase;
use crate::secret_store::SecretStoreService;
use crate::transcription::{
    AudioInput, ProviderCapabilities, Transcript, TranscriptionOptions, TranscriptionOutcome,
    TranscriptionProvider, TranscriptionProviderError,
};
use cleanup::CleanupJournal;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use transport::ReqwestGeminiApiClient;

const GEMINI_API_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const GEMINI_UPLOAD_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const GEMINI_API_KEY_HEADER: &str = "x-goog-api-key";
const GEMINI_UPLOAD_URL_HEADER: &str = "x-goog-upload-url";
const GEMINI_UPLOAD_PROTOCOL_HEADER: &str = "X-Goog-Upload-Protocol";
const GEMINI_UPLOAD_COMMAND_HEADER: &str = "X-Goog-Upload-Command";
const GEMINI_UPLOAD_OFFSET_HEADER: &str = "X-Goog-Upload-Offset";
const GEMINI_UPLOAD_CONTENT_LENGTH_HEADER: &str = "X-Goog-Upload-Header-Content-Length";
const GEMINI_UPLOAD_CONTENT_TYPE_HEADER: &str = "X-Goog-Upload-Header-Content-Type";
const DEFAULT_GEMINI_PROMPT: &str = "Transcribe the provided audio as plain text. Return only the transcription without summaries, speaker-label guesses, or extra commentary.";

pub const GEMINI_PROVIDER_NAME: &str = "gemini";
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.5-flash-lite";

#[derive(Clone)]
pub struct GeminiProvider {
    api_key_provider: Arc<dyn GeminiApiKeyProvider>,
    api_client: Arc<dyn GeminiApiClient>,
    active_job: Arc<tauri::async_runtime::Mutex<()>>,
    cleanup_journal: Option<CleanupJournal>,
}

impl GeminiProvider {
    pub fn new(secret_store_service: SecretStoreService) -> Self {
        Self::with_dependencies(
            Arc::new(secret_store_service),
            Arc::new(ReqwestGeminiApiClient::default()),
        )
    }

    pub(crate) fn with_cleanup_recovery(
        secret_store: SecretStoreService,
        database: HistoryDatabase,
    ) -> Self {
        let journal = CleanupJournal::new(database);
        let mut provider = Self::with_dependencies(
            Arc::new(secret_store),
            Arc::new(ReqwestGeminiApiClient::with_journal(journal.clone())),
        );
        provider.cleanup_journal = Some(journal);
        provider
    }

    pub(crate) fn schedule_cleanup_recovery(&self) {
        if let Some(journal) = self.cleanup_journal.clone() {
            let provider = self.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = provider.recover_pending_files(journal) {
                    eprintln!("Gemini cleanup recovery warning: {error}");
                }
            });
        }
    }

    fn recover_pending_files(
        &self,
        journal: CleanupJournal,
    ) -> Result<(), TranscriptionProviderError> {
        let due = journal.due()?;
        if due.is_empty() {
            return Ok(());
        }
        let api_key = self.api_key_provider.read_gemini_api_key()?;
        for name in due {
            if journal.claim(&name)? {
                if let Err(error) =
                    self.api_client
                        .delete_file(&api_key, &name, CleanupMode::Established)
                {
                    eprintln!("Gemini cleanup retry could not confirm deletion: {error}");
                }
            }
        }
        Ok(())
    }

    fn with_dependencies(
        api_key_provider: Arc<dyn GeminiApiKeyProvider>,
        api_client: Arc<dyn GeminiApiClient>,
    ) -> Self {
        Self {
            api_key_provider,
            api_client,
            active_job: Arc::default(),
            cleanup_journal: None,
        }
    }
}

#[async_trait::async_trait]
impl TranscriptionProvider for GeminiProvider {
    async fn transcribe(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        let job = self.active_job.clone().try_lock_owned().map_err(|_| {
            TranscriptionProviderError::new("A Gemini transcription is already running.")
        })?;
        let provider = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _job = job;
            let outcome = provider.transcribe_recording(input, options);
            provider.schedule_cleanup_recovery();
            outcome
        })
        .await
        .map_err(|_| {
            TranscriptionProviderError::new("Gemini transcription worker stopped unexpectedly.")
        })?
    }

    fn name(&self) -> &'static str {
        GEMINI_PROVIDER_NAME
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::new(true, false, false)
    }
}

impl GeminiProvider {
    fn transcribe_recording(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        let options = ResolvedGeminiOptions::from_options(options);
        let api_key = self.api_key_provider.read_gemini_api_key()?;
        let uploaded = match self.api_client.upload_file(&api_key, &input) {
            Ok(uploaded) => uploaded,
            Err(failure) => {
                let cleanup = failure
                    .remote_name
                    .as_deref()
                    .map(|name| {
                        self.api_client
                            .delete_file(&api_key, name, CleanupMode::UploadUnconfirmed)
                    })
                    .transpose();
                return Err(match cleanup {
                    Ok(_) => failure.error,
                    Err(error) => with_cleanup_error(failure.error, error),
                });
            }
        };

        let generated = self
            .api_client
            .generate_content(&api_key, &uploaded, &options);
        let cleanup =
            self.api_client
                .delete_file(&api_key, &uploaded.name, CleanupMode::Established);
        let text = generated.map_err(|error| match &cleanup {
            Ok(()) => error,
            Err(cleanup_error) => with_cleanup_error(error, cleanup_error.clone()),
        })?;

        Ok(TranscriptionOutcome {
            transcript: Transcript {
                text,
                provider: self.name().to_string(),
                model: Some(options.model),
                language: options.language,
                duration_ms: input.duration_ms,
            },
            remote_cleanup_error: cleanup.err().map(|error| {
                format!("Gemini file deletion could not be confirmed. Uploaded audio may remain until Gemini expires it. {error}")
            }),
        })
    }
}

fn with_cleanup_error(
    error: TranscriptionProviderError,
    cleanup_error: TranscriptionProviderError,
) -> TranscriptionProviderError {
    TranscriptionProviderError::new(format!(
        "{error}; Gemini file deletion could not be confirmed. Uploaded audio may remain until Gemini expires it. {cleanup_error}"
    ))
}
trait GeminiApiKeyProvider: Send + Sync {
    fn read_gemini_api_key(&self) -> Result<String, TranscriptionProviderError>;
}

impl GeminiApiKeyProvider for SecretStoreService {
    fn read_gemini_api_key(&self) -> Result<String, TranscriptionProviderError> {
        self.read_gemini_api_key()
            .map_err(TranscriptionProviderError::new)
    }
}

trait GeminiApiClient: Send + Sync {
    fn upload_file(
        &self,
        api_key: &str,
        input: &AudioInput,
    ) -> Result<GeminiUploadedFile, UploadFailure>;

    fn generate_content(
        &self,
        api_key: &str,
        uploaded_file: &GeminiUploadedFile,
        options: &ResolvedGeminiOptions,
    ) -> Result<String, TranscriptionProviderError>;

    fn delete_file(
        &self,
        api_key: &str,
        file_name: &str,
        mode: CleanupMode,
    ) -> Result<(), TranscriptionProviderError>;
}

#[derive(Clone, Copy)]
enum CleanupMode {
    Established,
    UploadUnconfirmed,
}

#[derive(Clone, Debug)]
struct ResolvedGeminiOptions {
    language: Option<String>,
    prompt: Option<String>,
    model: String,
}

impl ResolvedGeminiOptions {
    fn from_options(options: TranscriptionOptions) -> Self {
        Self {
            language: normalize_optional_text(options.language),
            prompt: normalize_optional_text(options.prompt),
            model: normalize_optional_text(options.model)
                .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string()),
        }
    }
}

fn normalize_optional_text(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GeminiUploadedFile {
    name: String,
    uri: String,
    mime_type: String,
}

#[derive(Clone, Debug)]
struct UploadFailure {
    error: TranscriptionProviderError,
    remote_name: Option<String>,
}

impl From<TranscriptionProviderError> for UploadFailure {
    fn from(error: TranscriptionProviderError) -> Self {
        Self {
            error,
            remote_name: None,
        }
    }
}
fn build_gemini_prompt(options: &ResolvedGeminiOptions) -> String {
    let mut segments = vec![DEFAULT_GEMINI_PROMPT.to_string()];

    if let Some(language) = options.language.as_deref() {
        segments.push(format!("Language hint: {language}."));
    }

    if let Some(prompt) = options.prompt.as_deref() {
        segments.push(format!("Additional instruction: {prompt}"));
    }

    segments.join("\n\n")
}

fn extract_gemini_transcript_text(response: &GeminiGenerateContentResponse) -> Option<String> {
    let text_segments = response
        .candidates
        .iter()
        .filter_map(|candidate| candidate.content.as_ref())
        .flat_map(|content| content.parts.iter())
        .filter(|part| !part.thought)
        .filter_map(|part| part.text.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();

    (!text_segments.is_empty()).then(|| text_segments.join("\n"))
}

#[derive(Debug, Serialize)]
struct GeminiUploadRequest {
    file: GeminiUploadMetadata,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiUploadMetadata {
    name: String,
    display_name: &'static str,
}

#[derive(Debug, Deserialize)]
struct GeminiUploadResponse {
    file: GeminiUploadResource,
}

#[derive(Debug, Deserialize)]
struct GeminiUploadResource {
    name: String,
    uri: String,
}

#[derive(Debug, Serialize)]
struct GeminiGenerateContentRequest {
    contents: Vec<GeminiRequestContent>,
}

#[derive(Debug, Serialize)]
struct GeminiRequestContent {
    parts: Vec<GeminiRequestPart>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum GeminiRequestPart {
    Text {
        text: String,
    },
    FileData {
        #[serde(rename = "fileData")]
        file_data: GeminiFileData,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiFileData {
    mime_type: String,
    file_uri: String,
}

#[derive(Debug, Deserialize)]
struct GeminiGenerateContentResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
}

#[derive(Debug, Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiResponseContent>,
}

#[derive(Debug, Deserialize)]
struct GeminiResponseContent {
    #[serde(default)]
    parts: Vec<GeminiResponsePart>,
}

#[derive(Debug, Deserialize)]
struct GeminiResponsePart {
    text: Option<String>,
    #[serde(default)]
    thought: bool,
}

#[cfg(test)]
mod tests {
    use super::{
        build_gemini_prompt, extract_gemini_transcript_text, AudioInput, GeminiApiClient,
        GeminiApiKeyProvider, GeminiFileData, GeminiGenerateContentRequest,
        GeminiGenerateContentResponse, GeminiProvider, GeminiRequestContent, GeminiRequestPart,
        GeminiResponseContent, GeminiResponsePart, GeminiUploadMetadata, GeminiUploadRequest,
        GeminiUploadedFile, ProviderCapabilities, ResolvedGeminiOptions, Transcript,
        TranscriptionOptions, TranscriptionProvider, TranscriptionProviderError,
        DEFAULT_GEMINI_MODEL, GEMINI_PROVIDER_NAME,
    };
    use super::{TranscriptionOutcome, UploadFailure};
    use crate::transcription::TranscriptionService;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    };

    #[test]
    fn audio_input_constructor_sets_fields() {
        let input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(1234));

        assert_eq!(input.path, PathBuf::from("recording.wav"));
        assert_eq!(input.mime_type, "audio/wav");
        assert_eq!(input.duration_ms, Some(1234));
    }

    #[test]
    fn transcription_options_default_to_empty_values() {
        assert_eq!(TranscriptionOptions::default().language, None);
        assert_eq!(TranscriptionOptions::default().prompt, None);
        assert_eq!(TranscriptionOptions::default().model, None);
    }

    #[test]
    fn provider_capabilities_constructor_sets_flags() {
        let capabilities = ProviderCapabilities::new(true, false, true);

        assert!(capabilities.supports_language_hint);
        assert!(!capabilities.supports_local_execution);
        assert!(capabilities.supports_timestamps);
    }

    #[test]
    fn provider_error_formats_message() {
        let error = TranscriptionProviderError::new("provider failed");

        assert_eq!(error.to_string(), "provider failed");
    }

    #[test]
    fn gemini_provider_exposes_expected_metadata() {
        let provider = GeminiProvider::with_dependencies(
            Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token")),
            Arc::new(FakeGeminiApiClient::default()),
        );

        assert_eq!(provider.name(), GEMINI_PROVIDER_NAME);
        assert_eq!(
            provider.capabilities(),
            ProviderCapabilities::new(true, false, false)
        );
    }

    #[test]
    fn gemini_provider_transcribes_audio_and_cleans_up_uploaded_file() {
        let api_key_provider = Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token"));
        let api_client = Arc::new(FakeGeminiApiClient {
            upload_result: Mutex::new(Ok(GeminiUploadedFile {
                name: "files/uploaded-audio".to_string(),
                uri: "https://example.test/files/uploaded-audio".to_string(),
                mime_type: "audio/wav".to_string(),
            })),
            generate_result: Mutex::new(Ok("First line\nSecond line".to_string())),
            delete_result: Mutex::new(Ok(())),
            ..Default::default()
        });
        let provider =
            GeminiProvider::with_dependencies(api_key_provider.clone(), api_client.clone());
        let input = AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210));
        let options = TranscriptionOptions {
            language: Some("  en-US  ".to_string()),
            prompt: Some("  keep punctuation  ".to_string()),
            model: None,
        };

        let outcome = tauri::async_runtime::block_on(provider.transcribe(input.clone(), options))
            .expect("Gemini provider should succeed");
        assert!(outcome.remote_cleanup_error.is_none());
        let transcript = outcome.transcript;
        let generate_calls = api_client
            .generate_calls
            .lock()
            .expect("generate_calls lock should succeed")
            .clone();
        let delete_calls = api_client
            .delete_calls
            .lock()
            .expect("delete_calls lock should succeed")
            .clone();

        assert_eq!(api_key_provider.call_count.load(Ordering::Relaxed), 1);
        assert_eq!(transcript.text, "First line\nSecond line");
        assert_eq!(transcript.provider, GEMINI_PROVIDER_NAME);
        assert_eq!(transcript.model.as_deref(), Some(DEFAULT_GEMINI_MODEL));
        assert_eq!(transcript.language.as_deref(), Some("en-US"));
        assert_eq!(transcript.duration_ms, Some(3210));
        assert_eq!(generate_calls.len(), 1);
        assert_eq!(generate_calls[0].api_key, "gemini-secret-token");
        assert_eq!(generate_calls[0].model, DEFAULT_GEMINI_MODEL);
        assert!(generate_calls[0].prompt.contains("Language hint: en-US."));
        assert!(generate_calls[0]
            .prompt
            .contains("Additional instruction: keep punctuation"));
        assert_eq!(
            delete_calls,
            vec![(
                "gemini-secret-token".to_string(),
                "files/uploaded-audio".to_string()
            )]
        );
        assert_eq!(
            api_client
                .upload_calls
                .lock()
                .expect("upload_calls lock should succeed")
                .as_slice(),
            &[("gemini-secret-token".to_string(), input)]
        );
    }

    #[test]
    fn gemini_upload_request_serializes_metadata_in_camel_case() {
        let payload = serde_json::to_value(GeminiUploadRequest {
            file: GeminiUploadMetadata {
                name: "files/speakex-test".into(),
                display_name: "SpeakEx recording",
            },
        })
        .expect("upload request should serialize");

        assert_eq!(
            payload,
            json!({
                "file": {
                    "name": "files/speakex-test",
                    "displayName": "SpeakEx recording"
                }
            })
        );
    }

    #[test]
    fn gemini_generate_content_request_serializes_file_data_in_camel_case() {
        let payload = serde_json::to_value(GeminiGenerateContentRequest {
            contents: vec![GeminiRequestContent {
                parts: vec![
                    GeminiRequestPart::Text {
                        text: build_gemini_prompt(&ResolvedGeminiOptions::from_options(
                            TranscriptionOptions::default(),
                        )),
                    },
                    GeminiRequestPart::FileData {
                        file_data: GeminiFileData {
                            mime_type: "audio/wav".to_string(),
                            file_uri: "https://example.test/files/uploaded-audio".to_string(),
                        },
                    },
                ],
            }],
        })
        .expect("generate content request should serialize");

        assert_eq!(
            payload,
            json!({
                "contents": [
                    {
                        "parts": [
                            {
                                "text": "Transcribe the provided audio as plain text. Return only the transcription without summaries, speaker-label guesses, or extra commentary."
                            },
                            {
                                "fileData": {
                                    "mimeType": "audio/wav",
                                    "fileUri": "https://example.test/files/uploaded-audio"
                                }
                            }
                        ]
                    }
                ]
            })
        );
    }

    #[test]
    fn gemini_provider_still_cleans_up_when_generation_fails() {
        let api_client = Arc::new(FakeGeminiApiClient {
            upload_result: Mutex::new(Ok(GeminiUploadedFile {
                name: "files/uploaded-audio".to_string(),
                uri: "https://example.test/files/uploaded-audio".to_string(),
                mime_type: "audio/wav".to_string(),
            })),
            generate_result: Mutex::new(Err(TranscriptionProviderError::new(
                "Gemini transcription request failed",
            ))),
            delete_result: Mutex::new(Ok(())),
            ..Default::default()
        });
        let provider = GeminiProvider::with_dependencies(
            Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token")),
            api_client.clone(),
        );

        let error = tauri::async_runtime::block_on(provider.transcribe(
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            TranscriptionOptions::default(),
        ))
        .expect_err("Gemini provider should return the transcription failure");

        assert_eq!(error.to_string(), "Gemini transcription request failed");
        assert_eq!(
            api_client
                .delete_calls
                .lock()
                .expect("delete_calls lock should succeed")
                .as_slice(),
            &[(
                "gemini-secret-token".to_string(),
                "files/uploaded-audio".to_string()
            )]
        );
    }

    #[test]
    fn gemini_provider_preserves_the_transcript_when_cleanup_fails() {
        let provider = GeminiProvider::with_dependencies(
            Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token")),
            Arc::new(FakeGeminiApiClient {
                upload_result: Mutex::new(Ok(GeminiUploadedFile {
                    name: "files/uploaded-audio".to_string(),
                    uri: "https://example.test/files/uploaded-audio".to_string(),
                    mime_type: "audio/wav".to_string(),
                })),
                generate_result: Mutex::new(Ok("Transcript text".to_string())),
                delete_result: Mutex::new(Err(TranscriptionProviderError::new(
                    "Gemini uploaded-file cleanup failed",
                ))),
                ..Default::default()
            }),
        );

        let outcome = tauri::async_runtime::block_on(provider.transcribe(
            AudioInput::new(PathBuf::from("recording.wav"), "audio/wav", Some(3210)),
            TranscriptionOptions::default(),
        ))
        .expect("cleanup failure must preserve the transcript");

        assert_eq!(outcome.transcript.text, "Transcript text");
        assert!(outcome
            .remote_cleanup_error
            .unwrap()
            .contains("Gemini file deletion could not be confirmed"));
    }

    #[test]
    fn gemini_provider_reports_combined_inference_and_cleanup_failures() {
        let client = Arc::new(FakeGeminiApiClient {
            upload_result: Mutex::new(Ok(GeminiUploadedFile {
                name: "files/uploaded-audio".into(),
                uri: "https://example.test/files/uploaded-audio".into(),
                mime_type: "audio/wav".into(),
            })),
            generate_result: Mutex::new(Err("inference failed".into())),
            delete_result: Mutex::new(Err("deletion failed".into())),
            ..Default::default()
        });
        let provider = GeminiProvider::with_dependencies(
            Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token")),
            client.clone(),
        );

        let error = tauri::async_runtime::block_on(provider.transcribe(
            AudioInput::new("recording.wav".into(), "audio/wav", Some(3210)),
            TranscriptionOptions::default(),
        ))
        .unwrap_err();

        assert!(error.message.contains("inference failed"));
        assert!(error.message.contains("deletion failed"));
        assert_eq!(client.generate_calls.lock().unwrap().len(), 1);
        assert_eq!(client.delete_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn gemini_provider_cleans_up_an_upload_with_an_ambiguous_outcome() {
        let client = Arc::new(FakeGeminiApiClient {
            upload_result: Mutex::new(Err(UploadFailure {
                error: "upload timed out".into(),
                remote_name: Some("files/pending-upload".into()),
            })),
            delete_result: Mutex::new(Ok(())),
            ..Default::default()
        });
        let provider = GeminiProvider::with_dependencies(
            Arc::new(FakeGeminiApiKeyProvider::with_key("gemini-secret-token")),
            client.clone(),
        );
        let error = tauri::async_runtime::block_on(provider.transcribe(
            AudioInput::new("recording.wav".into(), "audio/wav", Some(3210)),
            TranscriptionOptions::default(),
        ))
        .unwrap_err();
        assert_eq!(error.message, "upload timed out");
        assert!(client.generate_calls.lock().unwrap().is_empty());
        assert_eq!(
            client.delete_calls.lock().unwrap()[0].1,
            "files/pending-upload"
        );
    }

    #[test]
    fn extract_gemini_transcript_text_keeps_only_non_empty_transcript_parts() {
        let response = GeminiGenerateContentResponse {
            candidates: vec![super::GeminiCandidate {
                content: Some(GeminiResponseContent {
                    parts: vec![
                        GeminiResponsePart {
                            text: Some(" First line ".to_string()),
                            thought: false,
                        },
                        GeminiResponsePart {
                            text: None,
                            thought: false,
                        },
                        GeminiResponsePart {
                            text: Some("Internal reasoning".into()),
                            thought: true,
                        },
                        GeminiResponsePart {
                            text: Some("Second line".to_string()),
                            thought: false,
                        },
                    ],
                }),
            }],
        };

        assert_eq!(
            extract_gemini_transcript_text(&response),
            Some("First line\nSecond line".to_string())
        );
    }

    #[test]
    fn transcription_service_delegates_to_provider() {
        let service = TranscriptionService::new(Arc::new(FakeTranscriptionProvider));
        let input = AudioInput::new(PathBuf::from("note.m4a"), "audio/mp4", Some(900));
        let options = TranscriptionOptions {
            language: None,
            prompt: None,
            model: Some("delegated-custom".to_string()),
        };

        let transcript = tauri::async_runtime::block_on(service.transcribe(input, options))
            .expect("transcription service should delegate to the provider")
            .transcript;

        assert_eq!(service.provider_name(), "test-provider");
        assert_eq!(
            service.provider_capabilities(),
            ProviderCapabilities::new(true, false, true)
        );
        assert_eq!(transcript.text, "Delegated transcript for note.m4a");
        assert_eq!(transcript.provider, "test-provider");
        assert_eq!(transcript.model.as_deref(), Some("delegated-custom"));
        assert_eq!(transcript.language, None);
        assert_eq!(transcript.duration_ms, Some(900));
    }

    struct FakeTranscriptionProvider;

    #[async_trait::async_trait]
    impl TranscriptionProvider for FakeTranscriptionProvider {
        async fn transcribe(
            &self,
            input: AudioInput,
            options: TranscriptionOptions,
        ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
            let source_name = input
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("audio input");

            Ok(TranscriptionOutcome {
                transcript: Transcript {
                    text: format!("Delegated transcript for {source_name}"),
                    provider: self.name().to_string(),
                    model: options.model,
                    language: options.language,
                    duration_ms: input.duration_ms,
                },
                remote_cleanup_error: None,
            })
        }

        fn name(&self) -> &'static str {
            "test-provider"
        }

        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities::new(true, false, true)
        }
    }

    #[derive(Default)]
    struct FakeGeminiApiKeyProvider {
        api_key: Mutex<Option<String>>,
        error: Mutex<Option<TranscriptionProviderError>>,
        call_count: AtomicUsize,
    }

    impl FakeGeminiApiKeyProvider {
        fn with_key(api_key: &str) -> Self {
            Self {
                api_key: Mutex::new(Some(api_key.to_string())),
                error: Mutex::new(None),
                call_count: AtomicUsize::new(0),
            }
        }
    }

    impl GeminiApiKeyProvider for FakeGeminiApiKeyProvider {
        fn read_gemini_api_key(&self) -> Result<String, TranscriptionProviderError> {
            self.call_count.fetch_add(1, Ordering::Relaxed);
            if let Some(error) = self
                .error
                .lock()
                .expect("error lock should succeed")
                .clone()
            {
                return Err(error);
            }

            self.api_key
                .lock()
                .expect("api_key lock should succeed")
                .clone()
                .ok_or_else(|| TranscriptionProviderError::new("Gemini API key is not configured"))
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeGenerateCall {
        api_key: String,
        uploaded_file: GeminiUploadedFile,
        model: String,
        prompt: String,
    }

    struct FakeGeminiApiClient {
        upload_result: Mutex<Result<GeminiUploadedFile, UploadFailure>>,
        generate_result: Mutex<Result<String, TranscriptionProviderError>>,
        delete_result: Mutex<Result<(), TranscriptionProviderError>>,
        upload_calls: Mutex<Vec<(String, AudioInput)>>,
        generate_calls: Mutex<Vec<FakeGenerateCall>>,
        delete_calls: Mutex<Vec<(String, String)>>,
    }

    impl Default for FakeGeminiApiClient {
        fn default() -> Self {
            Self {
                upload_result: Mutex::new(Err(TranscriptionProviderError::new(
                    "upload result was not configured",
                )
                .into())),
                generate_result: Mutex::new(Err(TranscriptionProviderError::new(
                    "generate result was not configured",
                ))),
                delete_result: Mutex::new(Err(TranscriptionProviderError::new(
                    "delete result was not configured",
                ))),
                upload_calls: Mutex::new(Vec::new()),
                generate_calls: Mutex::new(Vec::new()),
                delete_calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl GeminiApiClient for FakeGeminiApiClient {
        fn upload_file(
            &self,
            api_key: &str,
            input: &AudioInput,
        ) -> Result<GeminiUploadedFile, UploadFailure> {
            self.upload_calls
                .lock()
                .expect("upload_calls lock should succeed")
                .push((api_key.to_string(), input.clone()));
            self.upload_result
                .lock()
                .expect("upload_result lock should succeed")
                .clone()
        }

        fn generate_content(
            &self,
            api_key: &str,
            uploaded_file: &GeminiUploadedFile,
            options: &ResolvedGeminiOptions,
        ) -> Result<String, TranscriptionProviderError> {
            self.generate_calls
                .lock()
                .expect("generate_calls lock should succeed")
                .push(FakeGenerateCall {
                    api_key: api_key.to_string(),
                    uploaded_file: uploaded_file.clone(),
                    model: options.model.clone(),
                    prompt: super::build_gemini_prompt(options),
                });
            self.generate_result
                .lock()
                .expect("generate_result lock should succeed")
                .clone()
        }

        fn delete_file(
            &self,
            api_key: &str,
            file_name: &str,
            _mode: super::CleanupMode,
        ) -> Result<(), TranscriptionProviderError> {
            self.delete_calls
                .lock()
                .expect("delete_calls lock should succeed")
                .push((api_key.to_string(), file_name.to_string()));
            self.delete_result
                .lock()
                .expect("delete_result lock should succeed")
                .clone()
        }
    }
}
