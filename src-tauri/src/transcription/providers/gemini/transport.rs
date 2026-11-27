use super::*;
use crate::recording_files::open_recording;
use reqwest::blocking::{Body, Client, Response};
use reqwest::header::{HeaderValue, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER};
use reqwest::{StatusCode, Url};
use serde::de::DeserializeOwned;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};
use tauri_plugin_store::JsonValue;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const START_TIMEOUT: Duration = Duration::from_secs(15);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(180);
const INFERENCE_TIMEOUT: Duration = Duration::from_secs(120);
const DELETE_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(10);
const MAX_DELETE_ATTEMPTS: u32 = 3;
const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Default)]
pub(super) struct ReqwestGeminiApiClient {
    http_client: OnceLock<Result<Client, TranscriptionProviderError>>,
    journal: Option<CleanupJournal>,
}

impl ReqwestGeminiApiClient {
    pub(super) fn with_journal(journal: CleanupJournal) -> Self {
        Self {
            journal: Some(journal),
            ..Default::default()
        }
    }

    fn client(&self) -> Result<&Client, TranscriptionProviderError> {
        self.http_client
            .get_or_init(|| {
                Client::builder()
                    .connect_timeout(CONNECT_TIMEOUT)
                    .redirect(reqwest::redirect::Policy::none())
                    .retry(reqwest::retry::never())
                    .build()
                    .map_err(|_| "Could not initialize Gemini HTTP client.".into())
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl GeminiApiClient for ReqwestGeminiApiClient {
    fn upload_file(
        &self,
        api_key: &str,
        input: &AudioInput,
    ) -> Result<GeminiUploadedFile, UploadFailure> {
        let (audio_file, size) = open_recording(&input.path).map_err(|_| {
            TranscriptionProviderError::new(
                "Failed to read audio input: recording is missing or invalid.",
            )
        })?;
        let client = self.client()?;
        let now = SystemTime::now();
        let name = format!(
            "files/speakex-{:016x}{:016x}",
            RandomState::new().hash_one(now),
            RandomState::new().hash_one(now),
        );
        let start = client
            .post(format!("{GEMINI_UPLOAD_BASE_URL}/upload/v1beta/files"))
            .header(GEMINI_API_KEY_HEADER, sensitive_key(api_key)?)
            .header(GEMINI_UPLOAD_PROTOCOL_HEADER, "resumable")
            .header(GEMINI_UPLOAD_COMMAND_HEADER, "start")
            .header(GEMINI_UPLOAD_CONTENT_LENGTH_HEADER, size)
            .header(GEMINI_UPLOAD_CONTENT_TYPE_HEADER, input.mime_type.as_str())
            .json(&GeminiUploadRequest {
                file: GeminiUploadMetadata {
                    name: name.clone(),
                    display_name: "SpeakeX recording",
                },
            })
            .timeout(START_TIMEOUT)
            .send();
        let start = ensure_success(start, "Gemini upload initialization failed")?;
        let upload_url = start
            .headers()
            .get(GEMINI_UPLOAD_URL_HEADER)
            .and_then(|value| value.to_str().ok())
            .and_then(gemini_url)
            .filter(|url| url.path() == "/upload/v1beta/files")
            .ok_or_else(|| {
                TranscriptionProviderError::new("Gemini returned an invalid upload session URL.")
            })?;

        // Record the resource before any audio can reach the provider.
        if let Some(journal) = &self.journal {
            journal.track(&name)?;
        }
        let finalized = (|| {
            let response = client
                .post(upload_url)
                .header(CONTENT_LENGTH, size)
                .header(CONTENT_TYPE, input.mime_type.as_str())
                .header(GEMINI_UPLOAD_OFFSET_HEADER, "0")
                .header(GEMINI_UPLOAD_COMMAND_HEADER, "upload, finalize")
                .body(Body::sized(audio_file.take(size), size))
                .timeout(UPLOAD_TIMEOUT)
                .send();
            let response = ensure_success(response, "Gemini file upload failed")?;
            let payload: GeminiUploadResponse =
                read_json(response, "Gemini file upload response was invalid")?;

            let expected_path = format!("/v1beta/{name}");
            if payload.file.name != name
                || !gemini_url(&payload.file.uri)
                    .is_some_and(|uri| uri.path() == expected_path && uri.query().is_none())
            {
                return Err("Gemini returned an unexpected file resource.".into());
            }
            Ok(GeminiUploadedFile {
                name: name.clone(),
                uri: payload.file.uri,
                mime_type: input.mime_type.clone(),
            })
        })();
        finalized.map_err(|error| UploadFailure {
            error,
            remote_name: Some(name),
        })
    }

    fn generate_content(
        &self,
        api_key: &str,
        uploaded_file: &GeminiUploadedFile,
        options: &ResolvedGeminiOptions,
    ) -> Result<String, TranscriptionProviderError> {
        if options.model.len() > 128
            || !options
                .model
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
        {
            return Err("Invalid Gemini model identifier.".into());
        }
        let response = self
            .client()?
            .post(format!(
                "{GEMINI_API_BASE_URL}/v1beta/models/{}:generateContent",
                options.model
            ))
            .header(GEMINI_API_KEY_HEADER, sensitive_key(api_key)?)
            .json(&GeminiGenerateContentRequest {
                contents: vec![GeminiRequestContent {
                    parts: vec![
                        GeminiRequestPart::Text {
                            text: build_gemini_prompt(options),
                        },
                        GeminiRequestPart::FileData {
                            file_data: GeminiFileData {
                                mime_type: uploaded_file.mime_type.clone(),
                                file_uri: uploaded_file.uri.clone(),
                            },
                        },
                    ],
                }],
            })
            .timeout(INFERENCE_TIMEOUT)
            .send();
        let response = ensure_success(response, "Gemini transcription request failed")?;
        let payload: GeminiGenerateContentResponse =
            read_json(response, "Gemini transcription response was invalid")?;
        extract_gemini_transcript_text(&payload)
            .ok_or_else(|| "Gemini transcription response did not contain transcript text".into())
    }

    fn delete_file(
        &self,
        api_key: &str,
        name: &str,
        mode: CleanupMode,
    ) -> Result<(), TranscriptionProviderError> {
        if !is_owned_file_name(name) {
            return Err("Invalid Gemini file resource.".into());
        }

        let key = sensitive_key(api_key)?;
        let client = self.client()?;
        let url = format!("{GEMINI_API_BASE_URL}/v1beta/{name}");
        let mut attempt = 0;
        loop {
            let response = client
                .delete(&url)
                .header(GEMINI_API_KEY_HEADER, key.clone())
                .timeout(DELETE_TIMEOUT)
                .send();
            if response
                .as_ref()
                .is_ok_and(|response| cleanup_confirmed(response.status(), mode))
            {
                if let Some(journal) = &self.journal {
                    if let Err(error) = journal.forget(name) {
                        eprintln!("Gemini deletion succeeded, but recovery state could not be updated: {error}");
                    }
                }
                return Ok(());
            }

            let jitter = RandomState::new().hash_one(attempt) % 150;
            match delete_retry_delay(&response, attempt, jitter) {
                Some(delay) => std::thread::sleep(delay),
                None => {
                    if let (Some(journal), Ok(response)) = (&self.journal, &response) {
                        if let Some(value) = response.headers().get(RETRY_AFTER) {
                            if let Err(error) = journal.defer(name, numeric_retry_after(value)) {
                                eprintln!("Gemini cleanup delay could not be saved: {error}");
                            }
                        }
                    }
                    return ensure_success(response, "Gemini uploaded-file cleanup failed")
                        .map(|_| ());
                }
            }
            attempt += 1;
        }
    }
}

fn cleanup_confirmed(status: StatusCode, mode: CleanupMode) -> bool {
    status.is_success()
        || (matches!(mode, CleanupMode::Established) && status == StatusCode::NOT_FOUND)
}

fn numeric_retry_after(header: &HeaderValue) -> Option<u64> {
    header.to_str().ok()?.trim().parse().ok()
}

fn is_owned_file_name(name: &str) -> bool {
    name.strip_prefix("files/speakex-").is_some_and(|id| {
        id.len() == 32
            && id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    })
}

fn sensitive_key(api_key: &str) -> Result<HeaderValue, TranscriptionProviderError> {
    let mut value = HeaderValue::from_str(api_key).map_err(|_| {
        TranscriptionProviderError::new("The configured Gemini API key is invalid.")
    })?;
    value.set_sensitive(true);
    Ok(value)
}

fn gemini_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.host_str() == Some("generativelanguage.googleapis.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

fn delete_retry_delay(
    response: &Result<Response, reqwest::Error>,
    attempt: u32,
    jitter_ms: u64,
) -> Option<Duration> {
    match response {
        Ok(response)
            if matches!(
                response.status().as_u16(),
                408 | 429 | 500 | 502 | 503 | 504
            ) =>
        {
            bounded_retry_delay(response.headers().get(RETRY_AFTER), attempt, jitter_ms)
        }
        Err(error) if error.is_timeout() || error.is_connect() => {
            bounded_retry_delay(None, attempt, jitter_ms)
        }
        _ => None,
    }
}

fn bounded_retry_delay(
    retry_after: Option<&HeaderValue>,
    attempt: u32,
    jitter_ms: u64,
) -> Option<Duration> {
    if attempt + 1 >= MAX_DELETE_ATTEMPTS {
        return None;
    }
    let backoff = Duration::from_millis(400 * (1 << attempt) + jitter_ms);
    let delay = match retry_after {
        None => backoff,
        Some(value) => {
            // If the server supplies a date or an invalid delay, stop rather than retry early.
            let seconds = numeric_retry_after(value)?;
            backoff.max(Duration::from_secs(seconds))
        }
    };
    (delay <= MAX_RETRY_DELAY).then_some(delay)
}

fn ensure_success(
    response: Result<Response, reqwest::Error>,
    context: &str,
) -> Result<Response, TranscriptionProviderError> {
    match response {
        Ok(response) if response.status().is_success() => Ok(response),
        Ok(response) => Err(format!(
            "{context}: Gemini API returned HTTP {}.",
            response.status().as_u16()
        )
        .into()),
        Err(error) if error.is_timeout() => {
            Err(format!("{context}: request timed out. It may have reached Gemini.").into())
        }
        Err(error) if error.is_connect() => Err(format!("{context}: could not connect.").into()),
        Err(_) => Err(format!("{context}: network request did not complete.").into()),
    }
}

fn read_json<T: DeserializeOwned>(
    response: Response,
    context: &str,
) -> Result<T, TranscriptionProviderError> {
    let invalid = || TranscriptionProviderError::new(context);
    let mut bytes = Vec::new();
    response
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err(invalid());
    }
    let value: JsonValue = std::str::from_utf8(&bytes)
        .map_err(|_| invalid())?
        .parse()
        .map_err(|_| invalid())?;
    T::deserialize(value).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_after_ambiguous_upload_requires_later_confirmation() {
        assert!(!cleanup_confirmed(
            StatusCode::NOT_FOUND,
            CleanupMode::UploadUnconfirmed
        ));
        assert!(cleanup_confirmed(
            StatusCode::NOT_FOUND,
            CleanupMode::Established
        ));
        assert!(cleanup_confirmed(
            StatusCode::NO_CONTENT,
            CleanupMode::UploadUnconfirmed
        ));
    }

    #[test]
    fn deletion_only_accepts_speakex_file_names() {
        assert!(is_owned_file_name(
            "files/speakex-0123456789abcdef0123456789abcdef"
        ));
        assert!(!is_owned_file_name("files/some-other-app"));
        assert!(!is_owned_file_name(
            "files/speakex-0123456789abcdef0123456789abcde/"
        ));
    }

    #[test]
    fn upload_session_url_requires_the_gemini_https_origin() {
        assert!(gemini_url(
            "https://generativelanguage.googleapis.com/upload/v1beta/files?upload_id=opaque"
        )
        .is_some());
        assert!(gemini_url("https://example.test/upload/v1beta/files").is_none());
        assert!(
            gemini_url("https://generativelanguage.googleapis.com:8080/upload/v1beta/files")
                .is_none()
        );
        assert!(
            gemini_url("http://generativelanguage.googleapis.com/upload/v1beta/files").is_none()
        );
    }

    #[test]
    fn cleanup_retry_delay_is_bounded_and_respects_server_delay() {
        assert_eq!(
            bounded_retry_delay(None, 0, 50),
            Some(Duration::from_millis(450))
        );
        assert_eq!(
            bounded_retry_delay(None, 1, 50),
            Some(Duration::from_millis(850))
        );
        assert_eq!(
            bounded_retry_delay(Some(&HeaderValue::from_static("3")), 0, 50),
            Some(Duration::from_secs(3))
        );
        assert_eq!(
            bounded_retry_delay(Some(&HeaderValue::from_static("30")), 0, 50),
            None
        );
        assert_eq!(
            bounded_retry_delay(
                Some(&HeaderValue::from_static("Fri, 01 Jan 2027 00:00:00 GMT")),
                0,
                50
            ),
            None
        );
        assert_eq!(bounded_retry_delay(None, 2, 50), None);
    }
}
