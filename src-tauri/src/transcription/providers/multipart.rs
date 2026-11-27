mod audio;

use crate::secret_store::SecretStoreService;
use crate::transcription::{
    AudioInput, ProviderCapabilities, ProviderId, Transcript, TranscriptionModel,
    TranscriptionOptions, TranscriptionOutcome, TranscriptionProvider, TranscriptionProviderError,
};
use reqwest::blocking::{Body, Client, Request};
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::StatusCode;
use serde::Deserialize;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::{Cursor, Read};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri_plugin_store::JsonValue;

const OPENAI_MODEL: &str = "gpt-transcribe";
pub(crate) const OPENROUTER_MODELS: &[TranscriptionModel] = &[
    TranscriptionModel {
        id: "openai/gpt-transcribe",
        label: "GPT Transcribe",
        download_size_bytes: None,
    },
    TranscriptionModel {
        id: "google/gemini-3.5-transcribe",
        label: "Gemini 3.5 Transcribe",
        download_size_bytes: None,
    },
    TranscriptionModel {
        id: "openai/whisper-large-v3-turbo",
        label: "Whisper Large V3 Turbo",
        download_size_bytes: None,
    },
];
const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;
const OPENROUTER_SEGMENT_SECONDS: u32 = 180;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MultipartEndpoint {
    OpenAi,
    OpenRouter,
}

impl MultipartEndpoint {
    fn id(self) -> ProviderId {
        match self {
            Self::OpenAi => ProviderId::OpenAi,
            Self::OpenRouter => ProviderId::OpenRouter,
        }
    }

    fn url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1/audio/transcriptions",
            Self::OpenRouter => "https://openrouter.ai/api/v1/audio/transcriptions",
        }
    }

    fn language_field(self) -> &'static str {
        match self {
            Self::OpenAi => "languages[]",
            Self::OpenRouter => "language",
        }
    }

    fn request_timeout(self) -> Duration {
        match self {
            Self::OpenAi => Duration::from_secs(300),
            Self::OpenRouter => Duration::from_secs(180),
        }
    }
}

pub(crate) struct MultipartTranscriptionProvider {
    endpoint: MultipartEndpoint,
    secrets: SecretStoreService,
    client: Arc<OnceLock<Result<Client, TranscriptionProviderError>>>,
    active_job: Arc<tauri::async_runtime::Mutex<()>>,
}

impl MultipartTranscriptionProvider {
    pub(crate) fn new(endpoint: MultipartEndpoint, secrets: SecretStoreService) -> Self {
        Self {
            endpoint,
            secrets,
            client: Arc::default(),
            active_job: Arc::default(),
        }
    }
}

#[async_trait::async_trait]
impl TranscriptionProvider for MultipartTranscriptionProvider {
    async fn transcribe(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        let endpoint = self.endpoint;
        let provider = endpoint.id();
        let label = provider.label();
        let model = options
            .model
            .as_deref()
            .filter(|model| {
                *model == self.default_model()
                    || self.models().iter().any(|entry| entry.id == *model)
            })
            .ok_or_else(|| format!("Unsupported {label} transcription model."))?
            .to_owned();

        let job = self.active_job.clone().try_lock_owned().map_err(|_| {
            TranscriptionProviderError::new(format!("A {label} transcription is already running."))
        })?;
        let secrets = self.secrets.clone();
        let client = self.client.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _job = job;
            let key = secrets.read_provider_api_key(provider)?;
            let recording = audio::prepare(&input.path)
                .map_err(|_| format!("SpeakeX could not prepare the recording for {label}."))?;
            let language = options.language.as_deref().and_then(language_code);
            let client = client
                .get_or_init(|| build_client(label))
                .as_ref()
                .map_err(Clone::clone)?;
            let send = |recording| submit(client, endpoint, &key, &model, language, recording);
            let response = match endpoint {
                MultipartEndpoint::OpenAi => send(recording)?,
                MultipartEndpoint::OpenRouter => transcribe_openrouter(&recording, send)?,
            };

            Ok(TranscriptionOutcome {
                transcript: Transcript {
                    text: response.text,
                    provider: provider.as_str().into(),
                    model: Some(model),
                    language: response
                        .language
                        .as_deref()
                        .or(language)
                        .map(str::to_ascii_lowercase),
                    duration_ms: input.duration_ms,
                },
                remote_cleanup_error: None,
            })
        })
        .await
        .map_err(|_| {
            TranscriptionProviderError::new(format!(
                "{label} transcription worker stopped unexpectedly."
            ))
        })?
    }

    fn name(&self) -> &'static str {
        self.endpoint.id().as_str()
    }

    fn default_model(&self) -> &'static str {
        match self.endpoint {
            MultipartEndpoint::OpenAi => OPENAI_MODEL,
            MultipartEndpoint::OpenRouter => OPENROUTER_MODELS[0].id,
        }
    }

    fn models(&self) -> &'static [TranscriptionModel] {
        match self.endpoint {
            MultipartEndpoint::OpenAi => &[],
            MultipartEndpoint::OpenRouter => OPENROUTER_MODELS,
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::new(true, false, false)
    }
}

fn transcribe_openrouter(
    recording: &[u8],
    mut send: impl FnMut(Vec<u8>) -> Result<TranscriptionResponse, TranscriptionProviderError>,
) -> Result<TranscriptionResponse, TranscriptionProviderError> {
    let chunks = audio::wav_segments(recording, OPENROUTER_SEGMENT_SECONDS)
        .map_err(|_| "SpeakeX could not prepare the recording for OpenRouter.")?;
    let mut text = Vec::new();
    let mut language = None;

    for (index, chunk) in chunks.enumerate() {
        let chunk = chunk.map_err(|_| "SpeakeX could not prepare the recording for OpenRouter.")?;
        let response = send(chunk).map_err(|error| {
            if index == 0 {
                error
            } else {
                format!("OpenRouter stopped at segment {}. {error}", index + 1).into()
            }
        })?;
        if !response.text.trim().is_empty() {
            text.push(response.text.trim().to_owned());
        }
        language = language.or(response.language);
    }

    Ok(TranscriptionResponse {
        text: text.join(" "),
        language,
    })
}

fn build_client(label: &str) -> Result<Client, TranscriptionProviderError> {
    Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| format!("Could not initialize {label} HTTP client.").into())
}

fn language_code(locale: &str) -> Option<&str> {
    let code = locale.split('-').next()?;
    (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(code)
}

fn submit(
    client: &Client,
    endpoint: MultipartEndpoint,
    key: &str,
    model: &str,
    language: Option<&str>,
    recording: Vec<u8>,
) -> Result<TranscriptionResponse, TranscriptionProviderError> {
    let request = build_request(client, endpoint, key, model, language, recording)?;
    let label = endpoint.id().label();
    let response = client.execute(request).map_err(|error| {
        if error.is_timeout() {
            format!("The {label} transcription request timed out.")
        } else {
            format!("The {label} transcription request could not be completed.")
        }
    })?;
    read_response(endpoint, response.status(), response)
}

fn build_request(
    client: &Client,
    endpoint: MultipartEndpoint,
    key: &str,
    model: &str,
    language: Option<&str>,
    recording: Vec<u8>,
) -> Result<Request, TranscriptionProviderError> {
    let label = endpoint.id().label();
    let mut authorization = HeaderValue::from_str(&format!("Bearer {key}"))
        .map_err(|_| format!("The {label} API key has invalid characters."))?;
    authorization.set_sensitive(true);
    let (content_type, size, body) = multipart(endpoint, model, language, recording)?;
    client
        .post(endpoint.url())
        .header(AUTHORIZATION, authorization)
        .header(CONTENT_TYPE, content_type)
        .body(Body::sized(body, size))
        .timeout(endpoint.request_timeout())
        .build()
        .map_err(|_| format!("SpeakeX could not build the {label} transcription request.").into())
}

fn multipart(
    endpoint: MultipartEndpoint,
    model: &str,
    language: Option<&str>,
    recording: Vec<u8>,
) -> Result<(String, u64, impl Read + Send + 'static), TranscriptionProviderError> {
    // The boundary uses request-local randomness and cannot occur in the file part.
    let boundary = format!(
        "SpeakeX-{:016x}{:016x}",
        RandomState::new().hash_one(0u8),
        RandomState::new().hash_one(0u8),
    );
    if recording
        .windows(boundary.len())
        .any(|window| window == boundary.as_bytes())
    {
        return Err("SpeakeX could not frame the audio upload.".into());
    }

    let mut prefix = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{model}\r\n"
    );
    if let Some(language) = language.and_then(language_code) {
        let language = language.to_ascii_lowercase();
        let field = endpoint.language_field();
        prefix.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{language}\r\n"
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
    endpoint: MultipartEndpoint,
    status: StatusCode,
    response: impl Read,
) -> Result<TranscriptionResponse, TranscriptionProviderError> {
    let label = endpoint.id().label();
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 => format!("{label} refused the configured API key or model access."),
            402 if endpoint == MultipartEndpoint::OpenRouter => {
                "OpenRouter reported insufficient credits (HTTP 402).".into()
            }
            429 => format!("{label} reported a rate limit or quota issue (HTTP 429)."),
            408 | 504 | 524 => format!(
                "{label} reported a transcription timeout (HTTP {status}).",
                status = status.as_u16()
            ),
            _ => format!(
                "{label} refused the transcription request (HTTP {}).",
                status.as_u16()
            ),
        }
        .into());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format!("SpeakeX could not read the {label} transcription response."))?;
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err(format!("The {label} transcription response exceeded the size limit.").into());
    }
    let invalid = || {
        TranscriptionProviderError::new(format!(
            "{label} returned an invalid transcription response."
        ))
    };
    let value: JsonValue = std::str::from_utf8(&bytes)
        .map_err(|_| invalid())?
        .parse()
        .map_err(|_| invalid())?;
    let response = ApiResponse::deserialize(value).map_err(|_| invalid())?;
    let language = response
        .languages
        .iter()
        .find_map(|detected| language_code(&detected.code))
        .or_else(|| response.language.as_deref().and_then(language_code))
        .map(str::to_owned);

    Ok(TranscriptionResponse {
        text: response.text,
        language,
    })
}

struct TranscriptionResponse {
    text: String,
    language: Option<String>,
}

#[derive(Deserialize)]
struct ApiResponse {
    text: String,
    #[serde(default)]
    languages: Vec<DetectedLanguage>,
    language: Option<String>,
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
        let (content_type, size, mut body) = multipart(
            MultipartEndpoint::OpenAi,
            OPENAI_MODEL,
            language_code("pt-BR"),
            audio.clone(),
        )
        .unwrap();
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

        let (_, _, mut auto) = multipart(
            MultipartEndpoint::OpenAi,
            OPENAI_MODEL,
            language_code("auto"),
            audio,
        )
        .unwrap();
        let mut sent = String::new();
        auto.read_to_string(&mut sent).unwrap();
        assert!(!sent.contains("name=\"languages[]\""));
    }

    #[test]
    fn parses_detected_language_without_exposing_failed_response_bodies() {
        let payload = r#"{"text":"Olá","languages":[{"code":"pt"}]}"#;
        let response = read_response(
            MultipartEndpoint::OpenAi,
            StatusCode::OK,
            payload.as_bytes(),
        )
        .unwrap();
        assert_eq!(response.text, "Olá");
        assert_eq!(response.language.as_deref(), Some("pt"));

        let payload = r#"{"error":{"message":"private provider response"}}"#;
        let error = read_response(
            MultipartEndpoint::OpenAi,
            StatusCode::TOO_MANY_REQUESTS,
            payload.as_bytes(),
        )
        .err()
        .unwrap();
        assert_eq!(
            error.message,
            "OpenAI reported a rate limit or quota issue (HTTP 429)."
        );
        assert!(read_response(
            MultipartEndpoint::OpenAi,
            StatusCode::OK,
            std::io::repeat(b' ')
        )
        .is_err());
    }

    #[test]
    fn openrouter_request_uses_its_endpoint_and_multipart_fields() {
        let endpoint = MultipartEndpoint::OpenRouter;
        let model = OPENROUTER_MODELS[1].id;
        let audio = b"RIFFbinary".to_vec();
        let request = build_request(
            &build_client("OpenRouter").unwrap(),
            endpoint,
            "example-test-key",
            model,
            Some("pt-BR"),
            audio.clone(),
        )
        .unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(
            request.url().as_str(),
            "https://openrouter.ai/api/v1/audio/transcriptions"
        );
        let authorization = &request.headers()[AUTHORIZATION];
        assert!(authorization.is_sensitive());
        assert_eq!(authorization, "Bearer example-test-key");
        assert!(request.headers()[CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("multipart/form-data; boundary="));

        let (_, size, mut body) = multipart(endpoint, model, Some("pt-BR"), audio).unwrap();
        let mut sent = String::new();
        body.read_to_string(&mut sent).unwrap();
        assert_eq!(sent.len() as u64, size);
        assert!(sent.contains("name=\"model\"\r\n\r\ngoogle/gemini-3.5-transcribe\r\n"));
        assert!(sent.contains("name=\"language\"\r\n\r\npt\r\n"));
        assert!(sent.contains("name=\"file\"; filename=\"recording.wav\""));
        assert!(!sent.contains("languages[]"));
    }

    #[test]
    fn openrouter_reads_json_and_sanitizes_error_responses() {
        let endpoint = MultipartEndpoint::OpenRouter;
        let response = read_response(
            endpoint,
            StatusCode::OK,
            r#"{"text":"Welcome","usage":{"seconds":2.5}}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(response.text, "Welcome");
        assert_eq!(response.language, None);

        for (status, text) in [
            (
                StatusCode::PAYMENT_REQUIRED,
                "OpenRouter reported insufficient credits (HTTP 402).",
            ),
            (
                StatusCode::GATEWAY_TIMEOUT,
                "OpenRouter reported a transcription timeout (HTTP 504).",
            ),
        ] {
            let error = read_response(endpoint, status, &b"private response"[..])
                .err()
                .unwrap();
            assert_eq!(error.message, text);
        }
    }

    #[test]
    fn openrouter_joins_segments_in_order_and_stops_after_an_error() {
        // One PCM sample per second keeps the test small while exercising all 15 minutes.
        let mut recording = Vec::new();
        let seconds = 900u32;
        crate::recording_files::write_wav_header(&mut recording, 1, 1, seconds * 2).unwrap();
        for sample in 0..seconds as i16 {
            recording.extend_from_slice(&sample.to_le_bytes());
        }
        let mut uploads = Vec::new();
        let result = transcribe_openrouter(&recording, |segment| {
            assert_eq!(&segment[0..4], b"RIFF");
            assert_eq!(segment.len(), 44 + OPENROUTER_SEGMENT_SECONDS as usize * 2);
            uploads.extend_from_slice(&segment[44..]);
            Ok(TranscriptionResponse {
                text: format!("{} ", uploads.len()),
                language: None,
            })
        })
        .unwrap();
        assert_eq!(uploads, recording[44..]);
        assert_eq!(result.text, "360 720 1080 1440 1800");

        let mut requests = 0;
        let error = transcribe_openrouter(&recording, |_| {
            requests += 1;
            if requests == 2 {
                Err("request timed out".into())
            } else {
                Ok(TranscriptionResponse {
                    text: "partial".into(),
                    language: None,
                })
            }
        })
        .err()
        .unwrap();
        assert_eq!(requests, 2);
        assert_eq!(
            error.message,
            "OpenRouter stopped at segment 2. request timed out"
        );
    }
}
