pub(super) mod models;

use self::models::{WhisperModels, DEFAULT_WHISPER_MODEL, WHISPER_MODELS};
use crate::recorder::MAX_RECORDING_DURATION;
use crate::recording_audio::PcmWav;
use crate::recording_files::open_recording;
use crate::transcription::{
    AudioInput, ProviderCapabilities, ProviderId, Transcript, TranscriptionLanguage,
    TranscriptionModel, TranscriptionOptions, TranscriptionOutcome, TranscriptionProvider,
    TranscriptionProviderError,
};
use std::io::BufReader;
use std::sync::{Arc, Mutex, OnceLock, TryLockError};
use std::thread;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const SAMPLE_RATE: u32 = 16_000;
const MAX_SAMPLES: u64 = (MAX_RECORDING_DURATION.as_secs() + 1) * SAMPLE_RATE as u64;
// Tiny and Base use the original multilingual vocabulary with 99 language tokens.
const MODEL_LANGUAGE_COUNT: i32 = 99;

#[derive(Clone)]
pub(crate) struct LocalWhisperProvider {
    models: WhisperModels,
    loaded: Arc<Mutex<Option<LoadedModel>>>,
}

struct LoadedModel {
    id: String,
    context: WhisperContext,
}

impl LocalWhisperProvider {
    pub(crate) fn new(models: WhisperModels) -> Self {
        Self {
            models,
            loaded: Arc::new(Mutex::new(None)),
        }
    }

    fn run(
        self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        let audio = prepare_audio(&input)?;
        let (text, detected_language) = self.decode(
            &audio,
            options.model.as_deref(),
            options.language.as_deref(),
            None,
        )?;
        if text.is_empty() {
            return Err("Local Whisper did not find speech in the recording.".into());
        }

        Ok(TranscriptionOutcome {
            transcript: Transcript {
                text,
                provider: self.name().to_owned(),
                model: Some(
                    options
                        .model
                        .unwrap_or_else(|| DEFAULT_WHISPER_MODEL.into()),
                ),
                language: detected_language,
                duration_ms: input.duration_ms,
            },
            remote_cleanup_error: None,
        })
    }

    pub(crate) fn decode_preview(
        &self,
        audio: &[f32],
        model: Option<&str>,
        language: Option<&str>,
    ) -> Result<String, TranscriptionProviderError> {
        // Preview phrases are capped at five seconds. 320 encoder frames cover
        // 6.4 seconds at Whisper's 20 ms encoder step, including room for padding.
        self.decode(audio, model, language, Some(320))
            .map(|(text, _)| text)
    }

    fn decode(
        &self,
        audio: &[f32],
        model: Option<&str>,
        language: Option<&str>,
        audio_context: Option<i32>,
    ) -> Result<(String, Option<String>), TranscriptionProviderError> {
        let mut loaded = self.loaded.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => "Local Whisper is already transcribing another recording.",
            TryLockError::Poisoned(_) => "Local Whisper is unavailable. Restart SpeakeX and retry.",
        })?;
        let model = model.unwrap_or(DEFAULT_WHISPER_MODEL);
        if loaded.as_ref().is_none_or(|cached| cached.id != model) {
            let bytes = self.models.load_verified(model)?;
            whisper_rs::install_logging_hooks();
            let mut parameters = WhisperContextParameters::default();
            parameters.use_gpu(false).flash_attn(true);
            let context = WhisperContext::new_from_buffer_with_params(&bytes, parameters)
                .map_err(|_| "SpeakeX could not load the verified Whisper model.")?;
            *loaded = Some(LoadedModel {
                id: model.to_owned(),
                context,
            });
        }
        let context = &loaded.as_ref().unwrap().context;

        let language = whisper_language(language);
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let threads = thread::available_parallelism().map_or(1, |count| count.get().min(4));
        params.set_n_threads(threads as i32);
        params.set_language(language);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if let Some(context) = audio_context {
            params.set_audio_ctx(context);
        }
        let mut state = context
            .create_state()
            .map_err(|_| "SpeakeX could not initialize Local Whisper for this recording.")?;
        state
            .full(params, audio)
            .map_err(|_| "Local Whisper could not transcribe this recording.")?;

        let mut transcript = String::new();
        for segment in state.as_iter() {
            let text = segment
                .to_str_lossy()
                .map_err(|_| "SpeakeX could not read the Local Whisper transcript.")?;
            transcript.push_str(&text);
        }
        let detected_language = whisper_rs::get_lang_str(state.full_lang_id_from_state());
        Ok((
            transcript.trim().to_owned(),
            detected_language.map(str::to_owned),
        ))
    }
}

#[async_trait::async_trait]
impl TranscriptionProvider for LocalWhisperProvider {
    async fn transcribe(
        &self,
        input: AudioInput,
        options: TranscriptionOptions,
    ) -> Result<TranscriptionOutcome, TranscriptionProviderError> {
        let provider = self.clone();
        tauri::async_runtime::spawn_blocking(move || provider.run(input, options))
            .await
            .map_err(|_| "Local Whisper stopped unexpectedly. The recording is still available.")?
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

    fn language_hints(&self) -> &'static [TranscriptionLanguage] {
        whisper_languages()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::new(true, true, false)
    }

    fn local_model_installed(&self, model: &str) -> Result<bool, TranscriptionProviderError> {
        Ok(self.models.installed(model)?)
    }
}

fn prepare_audio(input: &AudioInput) -> Result<Vec<f32>, TranscriptionProviderError> {
    let invalid = "SpeakeX could not read the recording as PCM audio.";
    let (file, size) = open_recording(&input.path).map_err(|_| invalid)?;
    let wav = PcmWav::read(BufReader::new(file), size).map_err(|_| invalid)?;
    let count = wav.mono_sample_count(SAMPLE_RATE);
    if count > MAX_SAMPLES {
        return Err("The recording is too long for Local Whisper.".into());
    }
    let mut samples = Vec::with_capacity(count as usize);
    wav.resample_mono(SAMPLE_RATE, |sample| {
        samples.push(f32::from(sample) / 32_768.0);
    })
    .map_err(|_| invalid)?;
    // Whisper expects at least 100 ms of input, even for a very short recording.
    samples.resize(samples.len().max(SAMPLE_RATE as usize / 10), 0.0);
    Ok(samples)
}

fn whisper_languages() -> &'static [TranscriptionLanguage] {
    static LANGUAGES: OnceLock<Vec<TranscriptionLanguage>> = OnceLock::new();
    LANGUAGES.get_or_init(|| {
        (0..MODEL_LANGUAGE_COUNT)
            .filter_map(|id| {
                Some(TranscriptionLanguage {
                    code: whisper_rs::get_lang_str(id)?,
                    name: whisper_rs::get_lang_str_full(id)?,
                })
            })
            .collect()
    })
}

fn whisper_language_code(code: &str) -> Option<&'static str> {
    whisper_languages()
        .iter()
        .find(|language| language.code == code)
        .map(|language| language.code)
}

fn whisper_language(hint: Option<&str>) -> Option<&'static str> {
    let code = hint?.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    whisper_language_code(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_language_hints_map_to_whisper_codes() {
        assert_eq!(whisper_language(Some("en-US")), Some("en"));
        assert_eq!(whisper_language(Some("pt-BR")), Some("pt"));
        assert_eq!(whisper_language(Some("ja")), Some("ja"));
        assert_eq!(whisper_language(Some("auto")), None);
        assert_eq!(whisper_language(None), None);
        assert_eq!(whisper_language(Some("e\0")), None);
        assert_eq!(whisper_language(Some("zz")), None);
        assert_eq!(whisper_language(Some("yue")), None);
    }

    #[test]
    fn catalog_exposes_the_shared_tiny_and_base_language_hints() {
        let provider = LocalWhisperProvider::new(WhisperModels::new(std::path::PathBuf::new()));
        let service = crate::transcription::TranscriptionService::new([(
            ProviderId::LocalWhisper,
            Arc::new(provider) as Arc<dyn TranscriptionProvider>,
        )]);
        let catalog = serde_json::to_value(service.descriptors()).unwrap();
        let local = &catalog[0];
        assert_eq!(local["models"][0]["id"], "tiny-q5_1");
        assert_eq!(local["models"][1]["id"], "base-q5_1");
        let hints = local["languageHints"].as_array().unwrap();
        let codes: std::collections::HashSet<_> = hints
            .iter()
            .map(|hint| hint["code"].as_str().unwrap())
            .collect();
        assert_eq!(hints.len(), 99);
        assert_eq!(codes.len(), 99);
        assert!(hints
            .iter()
            .any(|hint| hint["code"] == "ja" && hint["name"] == "japanese"));
        assert!(codes.contains("su"));
        assert!(!codes.contains("yue"));
    }
}
