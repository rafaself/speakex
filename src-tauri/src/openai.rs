mod audio;

use crate::secret_store::SecretStoreService;
use crate::transcription::{
    AudioInput, ProviderCapabilities, ProviderId, Transcript, TranscriptionOptions,
    TranscriptionOutcome, TranscriptionProvider, TranscriptionProviderError,
};
use reqwest::blocking::{Body, Client};
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::StatusCode;
use serde::Deserialize;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::{Cursor, Read};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri_plugin_store::JsonValue;

const ENDPOINT: &str = "https://api.openai.com/v1/audio/transcriptions";
const MODEL: &str = "gpt-transcribe";
const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) struct OpenAiProvider {
    secrets: SecretStoreService,
    client: Arc<OnceLock<Result<Client, TranscriptionProviderError>>>,
    active_job: Arc<tauri::async_runtime::Mutex<()>>,
}

impl OpenAiProvider {
    pub(crate) fn new(secrets: SecretStoreService) -> Self {
        Self {
            secrets,
            client: Arc::default(),
            active_job: Arc::default(),
        }
    }
}

#[async_trait::async_trait]
impl TranscriptionProvider for OpenAiProvider {
    async fn transcribe(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        if options.model.as_deref() != Some(MODEL) {
            return Err("Unsupported OpenAI transcription model.".into());
        }

        let job = self.active_job.clone().try_lock_owned().map_err(|_| {
            TranscriptionProviderError::new("An OpenAI transcription is already running.")
        })?;
        let secrets = self.secrets.clone();
        let client = self.client.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _job = job;
            let key = secrets.read_provider_api_key(ProviderId::OpenAi)?;
            let recording = audio::prepare(&input.path)
                .map_err(|_| "SpeakEx could not prepare the recording for OpenAI.")?;
            let language = options.language.as_deref().and_then(language_code);
            let client = client
                .get_or_init(build_client)
                .as_ref()
                .map_err(Clone::clone)?;
            let response = submit(client, ENDPOINT, &key, language, recording)?;

            Ok(TranscriptionOutcome {
                transcript: Transcript {
                    text: response.text,
                    provider: ProviderId::OpenAi.as_str().into(),
                    model: Some(MODEL.into()),
                    language: response
                        .languages
                        .iter()
                        .find_map(|detected| language_code(&detected.code))
                        .or(language)
                        .map(str::to_ascii_lowercase),
                    duration_ms: input.duration_ms,
                },
                remote_cleanup_error: None,
            })
        })
        .await
        .map_err(|_| {
            TranscriptionProviderError::new("OpenAI transcription worker stopped unexpectedly.")
        })?
    }

    fn name(&self) -> &'static str {
        ProviderId::OpenAi.as_str()
    }

    fn default_model(&self) -> &'static str {
        MODEL
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::new(true, false, false)
    }
}

fn build_client() -> Result<Client, TranscriptionProviderError> {
    Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| "Could not initialize OpenAI HTTP client.".into())
}

fn language_code(locale: &str) -> Option<&str> {
    let code = locale.split('-').next()?;
    (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(code)
}

fn submit(
    client: &Client,
    endpoint: &str,
    key: &str,
    language: Option<&str>,
    recording: Vec<u8>,
) -> Result<TranscriptionResponse, TranscriptionProviderError> {
    let mut authorization = HeaderValue::from_str(&format!("Bearer {key}"))
        .map_err(|_| "The OpenAI API key has invalid characters.")?;
    authorization.set_sensitive(true);
    let (content_type, size, body) = multipart(language, recording)?;
    let response = client
        .post(endpoint)
        .header(AUTHORIZATION, authorization)
        .header(CONTENT_TYPE, content_type)
        .body(Body::sized(body, size))
        .timeout(REQUEST_TIMEOUT)
        .send()
        .map_err(|error| {
            TranscriptionProviderError::new(if error.is_timeout() {
                "The OpenAI transcription request timed out."
            } else {
                "The OpenAI transcription request could not be completed."
            })
        })?;
    read_response(response.status(), response)
}

fn multipart(
    language: Option<&str>,
    recording: Vec<u8>,
) -> Result<(String, u64, impl Read + Send + 'static), TranscriptionProviderError> {
    // The boundary uses request-local randomness and cannot occur in the file part.
    let boundary = format!(
        "SpeakEx-{:016x}{:016x}",
        RandomState::new().hash_one(0u8),
        RandomState::new().hash_one(0u8),
    );
    if recording
        .windows(boundary.len())
        .any(|window| window == boundary.as_bytes())
    {
        return Err("SpeakEx could not frame the OpenAI audio upload.".into());
    }

    let mut prefix = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{MODEL}\r\n"
    );
    if let Some(language) = language.and_then(language_code) {
        let language = language.to_ascii_lowercase();
        prefix.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"languages[]\"\r\n\r\n{language}\r\n"
        ));
    }
    prefix.push_str(&format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"recording.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
    ));
    let suffix = format!("\r\n--{boundary}--\r\n");
    let size = (prefix.len() + recording.len() + suffix.len()) as u64;
    let body = Cursor::new(prefix.into_bytes())
        .chain(Cursor::new(recording))
        .chain(Cursor::new(suffix.into_bytes()));

    Ok((
        format!("multipart/form-data; boundary={boundary}"),
        size,
        body,
    ))
}

fn read_response(
    status: StatusCode,
    response: impl Read,
) -> Result<TranscriptionResponse, TranscriptionProviderError> {
    if !status.is_success() {
        return Err(match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                "OpenAI refused the configured API key or model access.".into()
            }
            StatusCode::TOO_MANY_REQUESTS => {
                "OpenAI reported a rate limit or quota issue (HTTP 429).".into()
            }
            _ => format!(
                "OpenAI refused the transcription request (HTTP {}).",
                status.as_u16()
            )
            .into(),
        });
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "SpeakEx could not read the OpenAI transcription response.")?;
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err("The OpenAI transcription response exceeded the size limit.".into());
    }
    let invalid =
        || TranscriptionProviderError::new("OpenAI returned an invalid transcription response.");
    let value: JsonValue = std::str::from_utf8(&bytes)
        .map_err(|_| invalid())?
        .parse()
        .map_err(|_| invalid())?;
    TranscriptionResponse::deserialize(value).map_err(|_| invalid())
}

#[derive(Deserialize)]
struct TranscriptionResponse {
    text: String,
    #[serde(default)]
    languages: Vec<DetectedLanguage>,
}

#[derive(Deserialize)]
struct DetectedLanguage {
    code: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_the_wav_model_and_language_as_multipart() {
        let audio = b"RIFFbinary\0audio".to_vec();
        let (content_type, size, mut body) =
            multipart(language_code("pt-BR"), audio.clone()).unwrap();
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap();
        let mut sent = String::new();
        body.read_to_string(&mut sent).unwrap();

        assert_eq!(sent.len() as u64, size);
        assert!(sent.starts_with(&format!("--{boundary}\r\n")));
        assert!(sent.ends_with(&format!("\r\n--{boundary}--\r\n")));
        assert!(sent.contains("name=\"model\"\r\n\r\ngpt-transcribe\r\n"));
        assert!(sent.contains("name=\"languages[]\"\r\n\r\npt\r\n"));
        assert!(
            sent.contains("name=\"file\"; filename=\"recording.wav\"\r\nContent-Type: audio/wav")
        );
        assert!(sent
            .as_bytes()
            .windows(audio.len())
            .any(|bytes| bytes == audio));

        let (_, _, mut auto) = multipart(language_code("auto"), audio).unwrap();
        let mut sent = String::new();
        auto.read_to_string(&mut sent).unwrap();
        assert!(!sent.contains("name=\"languages[]\""));
    }

    #[test]
    fn parses_detected_language_without_exposing_failed_response_bodies() {
        let payload = r#"{"text":"Olá","languages":[{"code":"pt"}]}"#;
        let response = read_response(StatusCode::OK, payload.as_bytes()).unwrap();
        assert_eq!(response.text, "Olá");
        assert_eq!(response.languages[0].code, "pt");

        let payload = r#"{"error":{"message":"private provider response"}}"#;
        let error = read_response(StatusCode::TOO_MANY_REQUESTS, payload.as_bytes())
            .err()
            .unwrap();
        assert_eq!(
            error.message,
            "OpenAI reported a rate limit or quota issue (HTTP 429)."
        );
        assert!(read_response(StatusCode::OK, std::io::repeat(b' ')).is_err());
    }
}
