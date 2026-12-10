use super::capture::{
    FinishedRecordingArtifact, RecordingRuntime, RuntimeCompletion, StartedRecordingCapture,
};
use super::{
    ActiveRecordingSession, CancelledRecording, RecorderError, RecorderPhase, RecorderSnapshot,
    RecorderTransition, RecordingLimitReason, StoppedRecording, DEFAULT_RECORDING_DURATION_MS,
};
use crate::recording_files::WAV_HEADER_BYTES;
use crate::recording_transcription::RecordingTranscriptionState;
use crate::transcription::AudioInput;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const RECORDING_MIME_TYPE: &str = "audio/wav";

pub(super) struct RecordingSession {
    id: String,
    started_at: Instant,
    max_duration: Duration,
    audio_path: PathBuf,
    input_device_name: String,
    sample_rate_hz: u32,
    channels: u16,
    runtime: Box<dyn RecordingRuntime>,
}

impl RecordingSession {
    pub(super) fn new(
        id: String,
        started_capture: StartedRecordingCapture,
        max_duration: Duration,
    ) -> Self {
        Self {
            id,
            started_at: Instant::now(),
            max_duration,
            audio_path: started_capture.audio_path,
            input_device_name: started_capture.input_device_name,
            sample_rate_hz: started_capture.sample_rate_hz,
            channels: started_capture.channels,
            runtime: started_capture.runtime,
        }
    }

    fn active_session(&self) -> ActiveRecordingSession {
        ActiveRecordingSession {
            id: self.id.clone(),
            input_device_name: self.input_device_name.clone(),
            max_duration_ms: self.max_duration_ms(),
        }
    }

    fn snapshot(&self, phase: RecorderPhase, sample_meter: bool) -> RecorderSnapshot {
        RecorderSnapshot {
            phase,
            active_session_id: Some(self.id.clone()),
            input_device_name: Some(self.input_device_name.clone()),
            elapsed_ms: Some(self.elapsed_ms()),
            input_peak: sample_meter.then(|| self.runtime.take_input_peak()),
            remaining_ms: Some(self.remaining_ms()),
            max_duration_ms: self.max_duration_ms(),
            limit_reached: false,
            limit_reason: None,
            last_completed_session_id: None,
        }
    }

    fn poll_completion(&mut self) -> Result<Option<FinishedRecordingArtifact>, RecorderError> {
        match self.runtime.poll_completion()? {
            Some(RuntimeCompletion::Stopped(artifact)) => Ok(Some(artifact)),
            Some(RuntimeCompletion::Cancelled) => Err(RecorderError::AudioStreamFailure {
                message: "recording thread returned an unexpected cancel result".to_string(),
            }),
            None => Ok(None),
        }
    }

    fn elapsed_ms(&self) -> u64 {
        self.started_at
            .elapsed()
            .min(self.max_duration)
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }

    fn remaining_ms(&self) -> u64 {
        self.max_duration_ms().saturating_sub(self.elapsed_ms())
    }

    fn max_duration_ms(&self) -> u64 {
        self.max_duration.as_millis().try_into().unwrap_or(u64::MAX)
    }

    fn finish_recording(
        self,
        finished: Option<FinishedRecordingArtifact>,
    ) -> Result<StoppedRecording, RecorderError> {
        let elapsed_ms = self.elapsed_ms();
        let max_duration_ms = self.max_duration_ms();
        let RecordingSession {
            id,
            audio_path,
            input_device_name,
            sample_rate_hz,
            channels,
            runtime,
            ..
        } = self;
        let finished = match finished {
            Some(artifact) => artifact,
            None => runtime.finish()?,
        };
        let duration_ms = match finished.limit_reason {
            Some(RecordingLimitReason::Duration) => max_duration_ms,
            Some(RecordingLimitReason::FileSize) => finished
                .file_size_bytes
                .saturating_sub(WAV_HEADER_BYTES)
                .saturating_mul(1000)
                .checked_div(
                    u64::from(sample_rate_hz) * u64::from(channels) * size_of::<i16>() as u64,
                )
                .unwrap_or(elapsed_ms),
            None => elapsed_ms,
        };
        Ok(StoppedRecording {
            session_id: id,
            audio_input: AudioInput::new(audio_path, RECORDING_MIME_TYPE, Some(duration_ms)),
            input_device_name,
            sample_rate_hz,
            channels,
            file_size_bytes: finished.file_size_bytes,
            max_duration_ms,
            limit_reached: finished.limit_reason.is_some(),
            limit_reason: finished.limit_reason,
        })
    }

    fn cancel_result(self) -> Result<CancelledRecording, RecorderError> {
        let cancelled_artifact = self.runtime.cancel()?;

        Ok(CancelledRecording {
            session_id: self.id,
            deleted_audio_path: cancelled_artifact.deleted_audio_path,
        })
    }
}

pub(super) struct LastStoppedRecording {
    pub(super) recording: StoppedRecording,
    pub(super) transcription: Arc<tauri::async_runtime::Mutex<RecordingTranscriptionState>>,
}

impl LastStoppedRecording {
    fn from_stopped(stopped: &StoppedRecording) -> Self {
        Self {
            recording: stopped.clone(),
            transcription: Arc::default(),
        }
    }
}

enum RecorderLifecycleState {
    Idle,
    Starting(RecordingSession),
    Recording(RecordingSession),
    Stopping(RecordingSession),
    Cancelling(RecordingSession),
}

impl RecorderLifecycleState {
    fn snapshot(&self, sample_meter: bool) -> RecorderSnapshot {
        match self {
            Self::Idle => RecorderSnapshot {
                phase: RecorderPhase::Idle,
                active_session_id: None,
                input_device_name: None,
                elapsed_ms: None,
                input_peak: None,
                remaining_ms: None,
                max_duration_ms: DEFAULT_RECORDING_DURATION_MS,
                limit_reached: false,
                limit_reason: None,
                last_completed_session_id: None,
            },
            Self::Starting(session) => session.snapshot(RecorderPhase::Starting, sample_meter),
            Self::Recording(session) => session.snapshot(RecorderPhase::Recording, sample_meter),
            Self::Stopping(session) => session.snapshot(RecorderPhase::Stopping, sample_meter),
            Self::Cancelling(session) => session.snapshot(RecorderPhase::Cancelling, sample_meter),
        }
    }
}

pub(super) struct RecorderLifecycle {
    state: RecorderLifecycleState,
    pub(super) last_stopped_recording: Option<LastStoppedRecording>,
}

impl Default for RecorderLifecycle {
    fn default() -> Self {
        Self {
            state: RecorderLifecycleState::Idle,
            last_stopped_recording: None,
        }
    }
}

impl RecorderLifecycle {
    pub(super) fn snapshot(&self) -> RecorderSnapshot {
        self.snapshot_with_meter(false)
    }

    pub(super) fn snapshot_with_meter(&self, sample_meter: bool) -> RecorderSnapshot {
        match &self.state {
            RecorderLifecycleState::Idle => {
                let mut snapshot = self.state.snapshot(false);
                if let Some(last_stopped_recording) = &self.last_stopped_recording {
                    let stopped = &last_stopped_recording.recording;
                    let elapsed_ms = stopped.audio_input.duration_ms.unwrap_or_default();
                    snapshot.input_device_name = Some(stopped.input_device_name.clone());
                    snapshot.elapsed_ms = Some(elapsed_ms);
                    snapshot.remaining_ms = Some(if stopped.limit_reached {
                        0
                    } else {
                        stopped.max_duration_ms.saturating_sub(elapsed_ms)
                    });
                    snapshot.max_duration_ms = stopped.max_duration_ms;
                    snapshot.limit_reached = stopped.limit_reached;
                    snapshot.limit_reason = stopped.limit_reason;
                    snapshot.last_completed_session_id = Some(stopped.session_id.clone());
                }

                snapshot
            }
            _ => self.state.snapshot(sample_meter),
        }
    }

    pub(super) fn refresh_recording(&mut self) -> Result<Option<StoppedRecording>, RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Recording(mut session) => match session.poll_completion()? {
                Some(finished_artifact) => {
                    let stopped = session.finish_recording(Some(finished_artifact))?;
                    self.last_stopped_recording =
                        Some(LastStoppedRecording::from_stopped(&stopped));

                    Ok(Some(stopped))
                }
                None => {
                    self.state = RecorderLifecycleState::Recording(session);
                    Ok(None)
                }
            },
            state => {
                self.state = state;
                Ok(None)
            }
        }
    }

    pub(super) fn begin_start(&mut self, session: RecordingSession) -> Result<(), RecorderError> {
        match self.state {
            RecorderLifecycleState::Idle => {
                self.last_stopped_recording = None;
                self.state = RecorderLifecycleState::Starting(session);
                Ok(())
            }
            _ => Err(RecorderError::TransitionRejected {
                attempted: RecorderTransition::Start,
                current_phase: self.state.snapshot(false).phase,
            }),
        }
    }

    pub(super) fn complete_start(&mut self) -> Result<ActiveRecordingSession, RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Starting(session) => {
                let active_session = session.active_session();
                self.state = RecorderLifecycleState::Recording(session);
                Ok(active_session)
            }
            state => {
                let current_phase = state.snapshot(false).phase;
                self.state = state;
                Err(RecorderError::TransitionRejected {
                    attempted: RecorderTransition::Start,
                    current_phase,
                })
            }
        }
    }

    pub(super) fn begin_stop(&mut self) -> Result<(), RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Recording(session) => {
                self.state = RecorderLifecycleState::Stopping(session);
                Ok(())
            }
            state => {
                let current_phase = state.snapshot(false).phase;
                self.state = state;
                Err(RecorderError::TransitionRejected {
                    attempted: RecorderTransition::Stop,
                    current_phase,
                })
            }
        }
    }

    pub(super) fn complete_stop(&mut self) -> Result<StoppedRecording, RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Stopping(session) => {
                let stopped = session.finish_recording(None)?;
                self.last_stopped_recording = Some(LastStoppedRecording::from_stopped(&stopped));

                Ok(stopped)
            }
            state => {
                let current_phase = state.snapshot(false).phase;
                self.state = state;
                Err(RecorderError::TransitionRejected {
                    attempted: RecorderTransition::Stop,
                    current_phase,
                })
            }
        }
    }

    pub(super) fn begin_cancel(&mut self) -> Result<(), RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Recording(session) => {
                self.state = RecorderLifecycleState::Cancelling(session);
                Ok(())
            }
            state => {
                let current_phase = state.snapshot(false).phase;
                self.state = state;
                Err(RecorderError::TransitionRejected {
                    attempted: RecorderTransition::Cancel,
                    current_phase,
                })
            }
        }
    }

    pub(super) fn complete_cancel(&mut self) -> Result<CancelledRecording, RecorderError> {
        match std::mem::replace(&mut self.state, RecorderLifecycleState::Idle) {
            RecorderLifecycleState::Cancelling(session) => {
                self.last_stopped_recording = None;
                session.cancel_result()
            }
            state => {
                let current_phase = state.snapshot(false).phase;
                self.state = state;
                Err(RecorderError::TransitionRejected {
                    attempted: RecorderTransition::Cancel,
                    current_phase,
                })
            }
        }
    }
}
