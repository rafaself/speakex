use crate::recording_audio::MonoResampler;
use crate::transcription::providers::LocalWhisperProvider;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RATE: u32 = 16_000;
const FRAME_SAMPLES: usize = 320;
const PRE_ROLL_FRAMES: usize = 8;
const PAUSE_FRAMES: usize = 22;
const MIN_SPEECH_FRAMES: usize = 8;
const RECORDER_FIRST_DRAFT_FRAMES: usize = 35;
const DRAFT_INTERVAL_FRAMES: usize = 45;
const MAX_FRAMES: usize = 250;
const QUIET_TAIL_FRAMES: usize = 6;
const RMS_THRESHOLD: u64 = 350 * 350;
const QUIET_RMS_THRESHOLD: u64 = 90 * 90;
const QUIET_SIGNAL_TO_NOISE_POWER: u64 = 4;
const NOISE_FLOOR_RISE_DIVISOR: u64 = 12;
const MAX_PACKET_AGE: Duration = Duration::from_secs(3);
const MAX_DRAFT_AGE: Duration = Duration::from_millis(750);

#[derive(Clone)]
pub(crate) struct LivePreview {
    pub(crate) whisper: LocalWhisperProvider,
    pub(crate) model: Option<&'static str>,
    pub(crate) language: Option<String>,
    pub(crate) output: PreviewOutput,
}

#[derive(Clone)]
pub(crate) enum PreviewOutput {
    Recorder(Arc<dyn Fn(LivePreviewUpdate) + Send + Sync>),
    #[cfg(target_os = "linux")]
    External(Arc<dyn Fn(ExternalPreview<'_>) + Send + Sync>),
}

#[cfg(target_os = "linux")]
pub(crate) enum ExternalPreview<'a> {
    Stable(&'a str),
    Completed(&'a str),
}

impl PreviewOutput {
    fn publish(&self, session_id: &str, update: PreviewText) {
        match self {
            Self::Recorder(publish) => publish(LivePreviewUpdate {
                session_id: session_id.into(),
                update,
            }),
            #[cfg(target_os = "linux")]
            Self::External(publish) => match &update {
                PreviewText::Draft { stable, .. } if !stable.is_empty() => {
                    publish(ExternalPreview::Stable(stable))
                }
                PreviewText::Phrase { text } => publish(ExternalPreview::Completed(text)),
                _ => {}
            },
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LivePreviewUpdate {
    session_id: String,
    update: PreviewText,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum PreviewText {
    Draft { stable: String, tail: String },
    Phrase { text: String },
    Paused,
}

struct Packet {
    bytes: Vec<u8>,
    captured_at: Instant,
    rate: u32,
    channels: u16,
}

#[derive(Default)]
struct PreviewState {
    active: AtomicBool,
    closed: AtomicBool,
    overflowed: AtomicBool,
}

impl PreviewState {
    fn stop(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.active.store(false, Ordering::Relaxed);
    }
}

pub(crate) struct PreviewInput {
    sender: SyncSender<Packet>,
    state: Arc<PreviewState>,
}

impl PreviewInput {
    #[cfg(target_os = "linux")]
    pub(crate) fn stop_on_source_change(&self) -> impl Fn() + Send + 'static {
        let state = self.state.clone();
        move || state.stop()
    }

    pub(crate) fn push(&self, bytes: &[u8], rate: u32, channels: u16) {
        if bytes.is_empty()
            || !self.state.active.load(Ordering::Relaxed)
            || self.state.closed.load(Ordering::Relaxed)
            || self.state.overflowed.load(Ordering::Relaxed)
        {
            return;
        }
        if bytes.len() > 64 * 1024
            || matches!(
                self.sender.try_send(Packet {
                    bytes: bytes.to_vec(),
                    captured_at: Instant::now(),
                    rate,
                    channels,
                }),
                Err(TrySendError::Full(_))
            )
        {
            self.state.overflowed.store(true, Ordering::Relaxed);
        }
    }
}

pub(super) struct PreviewWorker {
    state: Arc<PreviewState>,
    thread: Option<JoinHandle<()>>,
}

impl PreviewWorker {
    pub(crate) fn spawn(
        config: LivePreview,
        session_id: String,
    ) -> std::io::Result<(Self, PreviewInput)> {
        let (sender, receiver) = mpsc::sync_channel(512);
        let state: Arc<PreviewState> = Arc::default();
        let worker_state = state.clone();
        let thread = thread::Builder::new()
            .name("speakex-live-preview".into())
            .spawn(move || {
                run_preview(config, session_id, receiver, &worker_state);
            })?;
        let input = PreviewInput {
            sender,
            state: state.clone(),
        };
        Ok((
            Self {
                state,
                thread: Some(thread),
            },
            input,
        ))
    }

    pub(crate) fn arm(&self) {
        self.state.active.store(true, Ordering::Relaxed);
    }

    pub(crate) fn stop(&self) {
        self.state.stop();
    }
}

impl Drop for PreviewWorker {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_preview(
    config: LivePreview,
    session_id: String,
    receiver: Receiver<Packet>,
    state: &PreviewState,
) {
    // The capture backend arms the sender only after startup and device verification.
    let publish = |update| config.output.publish(&session_id, update);
    let first_packet = loop {
        if state.closed.load(Ordering::Relaxed) {
            return;
        }
        if state.overflowed.load(Ordering::Relaxed) {
            publish(PreviewText::Paused);
            state.active.store(false, Ordering::Relaxed);
            return;
        }
        match receiver.recv_timeout(Duration::from_millis(40)) {
            Ok(packet) => break packet,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    };
    let (rate, channels) = (first_packet.rate, first_packet.channels);
    if !(8_000..=384_000).contains(&rate) || !(1..=32).contains(&channels) {
        publish(PreviewText::Paused);
        state.active.store(false, Ordering::Relaxed);
        return;
    }
    let frame_bytes = usize::from(channels) * 2;
    let mut resampler = MonoResampler::new(rate, RATE);
    let mut frame = Vec::with_capacity(FRAME_SAMPLES);
    let mut next_packet = Some(first_packet);
    let mut previous_draft = String::new();
    let measure =
        cfg!(debug_assertions) && std::env::var_os("SPEAKEX_MEASURE_LIVE_PREVIEW").is_some();
    let is_recorder = matches!(config.output, PreviewOutput::Recorder(_));
    let mut segmenter = PhraseBuffer::new(is_recorder);
    let create_decoder = || {
        config
            .whisper
            .recorder_preview_decoder(config.model, config.language.as_deref())
    };
    // Verify and prepare the Recorder model while the first speech frames
    // accumulate. If another local decode is ending, retry when a draft is due.
    let mut decoder = is_recorder.then(|| create_decoder().ok()).flatten();
    let mut cadence = DraftCadence::new(is_recorder);

    while state.active.load(Ordering::Relaxed) {
        if state.overflowed.load(Ordering::Relaxed) {
            publish(PreviewText::Paused);
            break;
        }
        let packet = match next_packet
            .take()
            .map(Ok)
            .unwrap_or_else(|| receiver.recv_timeout(Duration::from_millis(40)))
        {
            Ok(packet) => packet,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if packet.captured_at.elapsed() > MAX_PACKET_AGE
            || (packet.rate, packet.channels) != (rate, channels)
            || !packet.bytes.len().is_multiple_of(frame_bytes)
        {
            publish(PreviewText::Paused);
            break;
        }
        let frames = packet.bytes.chunks_exact(frame_bytes);
        let frame_count = frames.len();
        for (index, input_frame) in frames.enumerate() {
            let mut window = None;
            resampler.push_frame(input_frame, |sample| {
                frame.push(sample);
                if frame.len() == FRAME_SAMPLES {
                    let pending =
                        Duration::from_secs_f64((frame_count - index - 1) as f64 / f64::from(rate));
                    let captured_at = packet
                        .captured_at
                        .checked_sub(pending)
                        .unwrap_or(packet.captured_at);
                    window = segmenter.push(&frame, captured_at, cadence);
                    frame.clear();
                }
            });
            let Some(window) = window else {
                continue;
            };
            if !state.active.load(Ordering::Relaxed) || state.overflowed.load(Ordering::Relaxed) {
                break;
            }
            if !window.complete && window.speech_end.elapsed() > MAX_DRAFT_AGE {
                continue;
            }
            let started = Instant::now();
            let result = if is_recorder {
                let ready = match &mut decoder {
                    Some(decoder) => Ok(decoder),
                    None => create_decoder().map(|ready| decoder.insert(ready)),
                };
                ready.and_then(|decoder| decoder.decode(&window.audio, window.complete))
            } else {
                config.whisper.decode_preview(
                    &window.audio,
                    config.model,
                    config.language.as_deref(),
                )
            };
            cadence.observe(started.elapsed());
            if !state.active.load(Ordering::Relaxed) || state.overflowed.load(Ordering::Relaxed) {
                break;
            }
            match result {
                Ok(text) if window.complete || !text.is_empty() => {
                    if window.complete {
                        previous_draft.clear();
                        publish(PreviewText::Phrase { text });
                    } else {
                        let (stable, tail) = split_draft(&previous_draft, &text);
                        publish(PreviewText::Draft {
                            stable: stable.into(),
                            tail: tail.into(),
                        });
                        previous_draft = text;
                    }
                    if measure {
                        eprintln!(
                            "Live preview: complete={} speech_start={}ms speech_end={}ms decode={}ms",
                            window.complete,
                            window.speech_start.elapsed().as_millis(),
                            window.speech_end.elapsed().as_millis(),
                            started.elapsed().as_millis()
                        );
                    }
                }
                // A rejected speech window breaks agreement between drafts.
                Ok(_) => previous_draft.clear(),
                Err(_) => {
                    publish(PreviewText::Paused);
                    state.active.store(false, Ordering::Relaxed);
                    break;
                }
            }
        }
    }
    state.active.store(false, Ordering::Relaxed);
}

fn split_draft<'a>(previous: &str, current: &'a str) -> (&'a str, &'a str) {
    // Only mark whole words as stable and keep the last word revisable.
    let boundary = current
        .char_indices()
        .zip(previous.chars())
        .take_while(|&((_, current), previous)| current == previous)
        .filter_map(|((offset, character), _)| character.is_whitespace().then_some(offset))
        .last()
        .unwrap_or(0);
    current.split_at(boundary)
}

struct AudioWindow {
    audio: Vec<f32>,
    speech_start: Instant,
    speech_end: Instant,
    complete: bool,
}

#[derive(Clone, Copy)]
struct DraftCadence {
    recorder: bool,
    decoded_once: bool,
    interval: usize,
}

impl DraftCadence {
    fn new(recorder: bool) -> Self {
        Self {
            recorder,
            decoded_once: false,
            interval: DRAFT_INTERVAL_FRAMES,
        }
    }

    fn frames(self, first: bool) -> usize {
        if self.recorder && first {
            RECORDER_FIRST_DRAFT_FRAMES
        } else {
            self.interval
        }
    }

    fn observe(&mut self, elapsed: Duration) {
        if !self.recorder {
            return;
        }
        if self.decoded_once {
            // Give the worker at least as much time between passes as it
            // spent decoding. Ignore the initial cold pass for scheduling.
            const FRAME_MS: u128 = FRAME_SAMPLES as u128 * 1_000 / RATE as u128;
            let busy_frames = (elapsed.as_millis() * 2).div_ceil(FRAME_MS);
            self.interval =
                busy_frames.clamp(DRAFT_INTERVAL_FRAMES as u128, MAX_FRAMES as u128) as usize;
        }
        self.decoded_once = true;
    }
}

#[derive(Default)]
struct PhraseBuffer {
    noise_power: Option<u64>,
    pre_roll: VecDeque<i16>,
    samples: Vec<i16>,
    voiced_frames: usize,
    last_draft_voiced_frames: usize,
    quiet_frames: usize,
    first_speech: Option<Instant>,
    last_speech: Option<Instant>,
}

impl PhraseBuffer {
    fn new(recorder: bool) -> Self {
        Self {
            noise_power: recorder.then_some(0),
            ..Self::default()
        }
    }

    fn is_voiced(&mut self, frame: &[i16]) -> bool {
        let power = frame
            .iter()
            .map(|&sample| i64::from(sample).pow(2) as u64)
            .sum::<u64>()
            / FRAME_SAMPLES as u64;
        if power >= RMS_THRESHOLD {
            return true;
        }

        self.noise_power.as_mut().is_some_and(|floor| {
            let threshold = (*floor * QUIET_SIGNAL_TO_NOISE_POWER).max(QUIET_RMS_THRESHOLD);
            // Use subthreshold frames to track background noise. Follow dips
            // immediately and rises gradually so quiet syllables can open a phrase.
            let lower_power = (*floor).min(power);
            *floor = lower_power + (power - lower_power) / NOISE_FLOOR_RISE_DIVISOR;
            power >= threshold
        })
    }

    fn push(
        &mut self,
        frame: &[i16],
        captured_at: Instant,
        cadence: DraftCadence,
    ) -> Option<AudioWindow> {
        let voiced = self.is_voiced(frame);
        if voiced {
            if self.samples.is_empty() {
                self.samples.extend(self.pre_roll.drain(..));
                self.first_speech = Some(captured_at);
            }
            self.voiced_frames += 1;
            self.quiet_frames = 0;
            self.last_speech = Some(captured_at);
        } else if self.samples.is_empty() {
            if self.pre_roll.len() == PRE_ROLL_FRAMES * FRAME_SAMPLES {
                self.pre_roll.drain(..FRAME_SAMPLES);
            }
            self.pre_roll.extend(frame);
            return None;
        } else {
            self.quiet_frames += 1;
        }
        self.samples.extend_from_slice(frame);
        let complete =
            self.quiet_frames >= PAUSE_FRAMES || self.samples.len() >= MAX_FRAMES * FRAME_SAMPLES;
        let draft_due = voiced
            && self.voiced_frames - self.last_draft_voiced_frames
                >= cadence.frames(self.last_draft_voiced_frames == 0);
        let window = if (complete || draft_due) && self.voiced_frames >= MIN_SPEECH_FRAMES {
            let trim = self.quiet_frames.saturating_sub(QUIET_TAIL_FRAMES) * FRAME_SAMPLES;
            Some(AudioWindow {
                audio: self.samples[..self.samples.len() - trim]
                    .iter()
                    .map(|&s| f32::from(s) / 32768.0)
                    .collect(),
                speech_start: self.first_speech.unwrap_or(captured_at),
                speech_end: self.last_speech.unwrap_or(captured_at),
                complete,
            })
        } else {
            None
        };
        if complete {
            self.samples.clear();
            self.voiced_frames = 0;
            self.last_draft_voiced_frames = 0;
            self.quiet_frames = 0;
            self.first_speech = None;
            self.last_speech = None;
        } else if draft_due {
            self.last_draft_voiced_frames = self.voiced_frames;
        }
        window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_opens_a_phrase_for_quiet_syllables_above_steady_noise() {
        let at = Instant::now();
        let mut phrases = PhraseBuffer::new(true);
        let mut feed = |samples: &[i16]| {
            samples
                .iter()
                .filter_map(|sample| {
                    phrases.push(&[*sample; FRAME_SAMPLES], at, DraftCadence::new(true))
                })
                .count()
        };

        assert_eq!(feed(&[100; MAX_FRAMES]), 0);
        for _ in 0..4 {
            assert_eq!(feed(&[245, 245, 100]), 0);
        }
        assert_eq!(feed(&[100; PAUSE_FRAMES]), 1);
        assert_eq!(feed(&[100; MAX_FRAMES]), 0);
    }

    #[test]
    fn emits_once_after_a_pause_and_ignores_silence_and_short_noise() {
        let mut phrases = PhraseBuffer::default();
        let at = Instant::now();
        let mut feed = |sample, frames| {
            (0..frames)
                .filter_map(|_| {
                    phrases.push(&[sample; FRAME_SAMPLES], at, DraftCadence::new(false))
                })
                .count()
        };
        assert_eq!(feed(0, 40), 0);
        assert_eq!(feed(1000, 2), 0);
        assert_eq!(feed(0, PAUSE_FRAMES), 0);
        assert_eq!(feed(1000, MIN_SPEECH_FRAMES), 0);
        assert_eq!(feed(0, PAUSE_FRAMES - 1), 0);
        assert_eq!(feed(0, 1), 1);
        assert_eq!(feed(0, 40), 0);
    }

    #[test]
    fn drafts_during_continuous_speech_and_finalizes_at_the_boundary() {
        let mut phrases = PhraseBuffer::default();
        let at = Instant::now();
        let windows = (1..=MAX_FRAMES + DRAFT_INTERVAL_FRAMES)
            .filter_map(|frame| {
                phrases
                    .push(&[1000; FRAME_SAMPLES], at, DraftCadence::new(false))
                    .map(|window| (frame, window.complete, window.audio.len() / FRAME_SAMPLES))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            windows,
            [
                (45, false, 45),
                (90, false, 90),
                (135, false, 135),
                (180, false, 180),
                (225, false, 225),
                (250, true, 250),
                (295, false, 45),
            ]
        );
    }

    #[test]
    fn recorder_starts_earlier_and_leaves_time_between_slow_drafts() {
        let mut cadence = DraftCadence::new(true);
        assert_eq!(cadence.frames(true), 35);
        cadence.observe(Duration::from_secs(1));
        assert_eq!(cadence.frames(false), 45);
        cadence.observe(Duration::from_millis(521));
        assert_eq!(cadence.frames(false), 53);
        cadence.observe(Duration::from_millis(100));
        assert_eq!(cadence.frames(false), 45);

        let mut phrases = PhraseBuffer::default();
        let at = Instant::now();
        let drafts = (1..=MAX_FRAMES + RECORDER_FIRST_DRAFT_FRAMES)
            .filter_map(|frame| {
                phrases
                    .push(&[1000; FRAME_SAMPLES], at, cadence)
                    .map(|window| (frame, window.complete))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            drafts,
            [
                (35, false),
                (80, false),
                (125, false),
                (170, false),
                (215, false),
                (250, true),
                (285, false),
            ]
        );
    }

    #[test]
    fn only_marks_matching_whole_words_as_stable() {
        assert_eq!(split_draft("", "Olá mundo"), ("", "Olá mundo"));
        assert_eq!(split_draft("Olá mû", "Olá mundo"), ("Olá", " mundo"));
        assert_eq!(split_draft("Olá tudo", "Olá tudo"), ("Olá", " tudo"));
        assert_eq!(split_draft("há voz", "hà voz"), ("", "hà voz"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn external_preview_sends_confirmed_words_and_segment_boundaries() {
        let updates = Arc::new(std::sync::Mutex::new(Vec::new()));
        let received = updates.clone();
        let output = PreviewOutput::External(Arc::new(move |update| {
            received.lock().unwrap().push(match update {
                ExternalPreview::Stable(text) => (text.to_owned(), false),
                ExternalPreview::Completed(text) => (text.to_owned(), true),
            });
        }));

        for (stable, tail) in [("", "Olá"), ("Olá", " mundo")] {
            output.publish(
                "session",
                PreviewText::Draft {
                    stable: stable.into(),
                    tail: tail.into(),
                },
            );
        }
        output.publish(
            "session",
            PreviewText::Phrase {
                text: "Olá mundo.".into(),
            },
        );

        assert_eq!(
            *updates.lock().unwrap(),
            [("Olá".into(), false), ("Olá mundo.".into(), true)]
        );
    }
}
