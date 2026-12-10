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
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::thread;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperSegment,
    WhisperState, WhisperTokenId,
};

const SAMPLE_RATE: u32 = 16_000;
const MAX_SAMPLES: u64 = (MAX_RECORDING_DURATION.as_secs() + 1) * SAMPLE_RATE as u64;
const LIVE_NO_SPEECH_THRESHOLD: f32 = 0.6;
const LIVE_MIN_TEXT_LOG_PROBABILITY: f32 = -2.0;
// 320 encoder steps at 20 ms each cover a five-second phrase with room for padding.
const LIVE_AUDIO_CONTEXT: i32 = 320;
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

pub(crate) struct RecorderPreviewDecoder<'a> {
    whisper: &'a LocalWhisperProvider,
    state: WhisperState,
    language: Option<&'static str>,
    end_of_text: WhisperTokenId,
}

impl RecorderPreviewDecoder<'_> {
    pub(crate) fn decode(
        &mut self,
        audio: &[f32],
        complete: bool,
    ) -> Result<String, TranscriptionProviderError> {
        let _inference = self.whisper.lock_model()?;
        let context = recorder_preview_context(audio.len(), self.language.is_some(), complete);
        decode_samples(
            &mut self.state,
            self.end_of_text,
            audio,
            self.language,
            Some(context),
            true,
        )
        .map(|(text, _)| text)
    }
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
        self.decode(audio, model, language, Some(LIVE_AUDIO_CONTEXT))
            .map(|(text, _)| text)
    }

    pub(crate) fn recorder_preview_decoder(
        &self,
        model: Option<&str>,
        language: Option<&str>,
    ) -> Result<RecorderPreviewDecoder<'_>, TranscriptionProviderError> {
        let loaded = self.load_model(model)?;
        let context = &loaded.as_ref().unwrap().context;
        let language = whisper_language(language);
        let mut state = new_whisper_state(context)?;
        let end_of_text = context.token_eot();
        if language.is_none() {
            // Whisper runs language detection before setting the encoder size.
            // Prime scratch with a short silent pass so the first real window
            // uses the preview size instead of the model's 30-second default.
            let silent = [0.0; SAMPLE_RATE as usize * 12 / 100];
            decode_samples(
                &mut state,
                end_of_text,
                &silent,
                Some("en"),
                Some(LIVE_AUDIO_CONTEXT),
                true,
            )?;
        }
        Ok(RecorderPreviewDecoder {
            whisper: self,
            state,
            language,
            end_of_text,
        })
    }

    fn decode(
        &self,
        audio: &[f32],
        model: Option<&str>,
        language: Option<&str>,
        audio_context: Option<i32>,
    ) -> Result<(String, Option<String>), TranscriptionProviderError> {
        let loaded = self.load_model(model)?;
        let context = &loaded.as_ref().unwrap().context;
        let mut state = new_whisper_state(context)?;
        decode_samples(
            &mut state,
            context.token_eot(),
            audio,
            whisper_language(language),
            audio_context,
            false,
        )
    }

    fn lock_model(
        &self,
    ) -> Result<MutexGuard<'_, Option<LoadedModel>>, TranscriptionProviderError> {
        self.loaded.try_lock().map_err(|error| {
            match error {
                TryLockError::WouldBlock => {
                    "Local Whisper is already transcribing another recording."
                }
                TryLockError::Poisoned(_) => {
                    "Local Whisper is unavailable. Restart SpeakeX and retry."
                }
            }
            .into()
        })
    }

    fn load_model(
        &self,
        model: Option<&str>,
    ) -> Result<MutexGuard<'_, Option<LoadedModel>>, TranscriptionProviderError> {
        let mut loaded = self.lock_model()?;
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
        Ok(loaded)
    }
}

fn new_whisper_state(context: &WhisperContext) -> Result<WhisperState, TranscriptionProviderError> {
    context
        .create_state()
        .map_err(|_| "SpeakeX could not initialize Local Whisper for this recording.".into())
}

fn recorder_preview_context(samples: usize, explicit_language: bool, complete: bool) -> i32 {
    // Language detection uses the previous pass's encoder size. Keep it fixed
    // for auto-detection so it always covers the next phrase in its entirety.
    if !explicit_language || complete {
        return LIVE_AUDIO_CONTEXT;
    }
    if samples <= SAMPLE_RATE as usize * 3 / 2 {
        128
    } else if samples <= SAMPLE_RATE as usize * 3 {
        224
    } else {
        LIVE_AUDIO_CONTEXT
    }
}

fn recorder_token_budget(samples: usize) -> i32 {
    // Leave room for speech in token-dense languages without letting a short
    // preview stall on hundreds of repeated tokens.
    let seconds = samples.div_ceil(SAMPLE_RATE as usize).clamp(1, 5);
    (12 * seconds + 12) as i32
}

fn decode_samples(
    state: &mut WhisperState,
    end_of_text: WhisperTokenId,
    audio: &[f32],
    language: Option<&str>,
    audio_context: Option<i32>,
    fast_preview: bool,
) -> Result<(String, Option<String>), TranscriptionProviderError> {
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
    let token_budget = fast_preview.then(|| recorder_token_budget(audio.len()));
    if let Some(budget) = token_budget {
        // Drafts are independent guesses. Reuse the allocation, clear the text
        // prompt from the previous guess, and let newer speech replace an
        // uncertain draft instead of asking Whisper to decode it repeatedly.
        params.set_no_context(true);
        params.set_temperature_inc(0.0);
        params.set_max_tokens(budget);
    }
    state
        .full(params, audio)
        .map_err(|_| "Local Whisper could not transcribe this recording.")?;

    let mut transcript = String::new();
    for segment in state.as_iter() {
        if audio_context.is_some() && !is_likely_live_speech(&segment, end_of_text, token_budget) {
            continue;
        }
        let text = segment
            .to_str_lossy()
            .map_err(|_| "SpeakeX could not read the Local Whisper transcript.")?;
        transcript.push_str(&text);
    }
    let detected_language = whisper_rs::get_lang_str(state.full_lang_id_from_state());
    let mut text = strip_captions(&transcript, fast_preview);
    if audio_context.is_some() && !text.contains(char::is_alphanumeric) {
        text.clear();
    }
    Ok((text, detected_language.map(str::to_owned)))
}

fn is_likely_live_speech(
    segment: &WhisperSegment<'_>,
    end_of_text: WhisperTokenId,
    token_budget: Option<i32>,
) -> bool {
    if segment.no_speech_probability() >= LIVE_NO_SPEECH_THRESHOLD
        || token_budget.is_some_and(|budget| segment.n_tokens() >= budget)
    {
        return false;
    }
    // Music can still score low on the no-speech token. Check how confident
    // Whisper was in the text itself, excluding timestamps and control tokens.
    let tokens = || {
        (0..segment.n_tokens())
            .filter_map(|index| segment.get_token(index))
            .map(|token| token.token_data())
            .filter(|token| token.id < end_of_text)
    };
    let (sum, count) = tokens().fold((0.0, 0), |(sum, count), token| {
        (sum + token.plog, count + 1)
    });
    count > 0
        && sum / count as f32 >= LIVE_MIN_TEXT_LOG_PROBABILITY
        && (token_budget.is_none()
            || !has_preview_token_loop(&tokens().map(|token| token.id).collect::<Vec<_>>()))
}

fn has_preview_token_loop(tokens: &[WhisperTokenId]) -> bool {
    (1..=6).any(|period| {
        // A handful of intentionally repeated words can be legitimate.
        let repeated_tokens = period * 6;
        tokens.windows(repeated_tokens).any(|window| {
            window
                .chunks_exact(period)
                .all(|phrase| phrase == &window[..period])
        })
    })
}

fn strip_captions(mut text: &str, recorder_preview: bool) -> String {
    let mut speech = String::with_capacity(text.len());
    let mut removed_caption = false;
    while let Some(start) = text.find(['[', '(']) {
        speech.push_str(&text[..start]);
        let open = text.as_bytes()[start];
        let remaining = &text[start + 1..];
        let close = if open == b'[' { ']' } else { ')' };
        let caption_end = remaining.find(['[', ']', '(', ')']).filter(|&end| {
            remaining[end..].starts_with(close)
                && is_non_speech_caption(&remaining[..end], recorder_preview)
        });
        if let Some(end) = caption_end {
            removed_caption = true;
            text = remaining[end + 1..].trim_start_matches([' ', '\t']);
            speech.truncate(speech.trim_end_matches([' ', '\t']).len());
            if !speech.is_empty()
                && !speech.ends_with(char::is_whitespace)
                && !text.is_empty()
                && !text.starts_with(char::is_whitespace)
                && !text.starts_with(['.', ',', '!', '?', ':', ';', ')', ']'])
            {
                speech.push(' ');
            }
        } else {
            speech.push(char::from(open));
            text = remaining;
        }
    }
    speech.push_str(text);
    if removed_caption && !speech.contains(char::is_alphanumeric) {
        return String::new();
    }
    speech.trim().to_owned()
}

fn is_non_speech_caption(text: &str, recorder_preview: bool) -> bool {
    let label = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    matches!(
        label.as_str(),
        "music"
            | "music playing"
            | "music plays"
            | "music fades"
            | "music fades out"
            | "background music"
            | "instrumental music"
            | "soft music"
            | "upbeat music"
            | "dramatic music"
            | "mysterious music"
            | "gentle music"
            | "música"
            | "música tocando"
            | "música de fundo"
            | "blank_audio"
            | "blank audio"
            | "silence"
            | "no speech"
    ) || (recorder_preview && label == "crickets chirping")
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

    fn strip_non_speech_captions(text: &str) -> String {
        strip_captions(text, false)
    }

    #[test]
    fn recorder_discards_an_instrumental_fixture_caption() {
        assert_eq!(strip_captions("(crickets chirping)", true), "");
        assert_eq!(
            strip_captions("(crickets chirping) I hear crickets chirping.", true),
            "I hear crickets chirping."
        );
        assert_eq!(
            strip_captions("(crickets chirping)", false),
            "(crickets chirping)"
        );
    }

    #[test]
    fn recorder_uses_short_encoder_buckets_only_for_explicit_drafts() {
        assert_eq!(recorder_preview_context(12_000, true, false), 128);
        assert_eq!(recorder_preview_context(32_000, true, false), 224);
        assert_eq!(recorder_preview_context(80_000, true, false), 320);
        assert_eq!(recorder_preview_context(12_000, false, false), 320);
        assert_eq!(recorder_preview_context(12_000, true, true), 320);
        assert_eq!(recorder_token_budget(12_000), 24);
        assert_eq!(recorder_token_budget(80_000), 72);
    }

    #[test]
    fn rejects_preview_decode_loops_but_accepts_short_repeated_words() {
        assert!(has_preview_token_loop(&[1; 6]));
        assert!(has_preview_token_loop(&[2, 3, 4].repeat(6)));
        assert!(!has_preview_token_loop(&[1, 1, 1, 2, 3, 4]));
        assert!(!has_preview_token_loop(&[2, 3, 4].repeat(5)));
    }

    #[test]
    fn removes_repeated_music_captions_and_preserves_spoken_music() {
        assert_eq!(
            strip_non_speech_captions(
                "[ Music ] [MUSIC PLAYING] It's not music. [ Music ] Hey, how are you?"
            ),
            "It's not music. Hey, how are you?"
        );
        assert_eq!(
            strip_non_speech_captions("Olá (MÚSICA DE FUNDO) mundo [música tocando]."),
            "Olá mundo."
        );
        assert_eq!(strip_non_speech_captions("[Music]	[Music playing]."), "");
        assert_eq!(
            strip_non_speech_captions("Hello[Music]world"),
            "Hello world"
        );
        assert_eq!(
            strip_non_speech_captions("(mysterious music) [music fades out]"),
            ""
        );
    }

    #[test]
    fn removes_whisper_blank_audio_captions() {
        assert_eq!(strip_non_speech_captions("[BLANK_AUDIO]"), "");
        assert_eq!(
            strip_non_speech_captions("There was silence. [Silence] Keep going."),
            "There was silence. Keep going."
        );
    }

    #[test]
    fn leaves_other_bracketed_words_and_punctuation_in_place() {
        assert_eq!(
            strip_non_speech_captions("Pick [music theory] and (voice)."),
            "Pick [music theory] and (voice)."
        );
        assert_eq!(
            strip_non_speech_captions("Keep [this (phrase)] and [unfinished."),
            "Keep [this (phrase)] and [unfinished."
        );
    }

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
