mod capture;
mod cpal_backend;
mod lifecycle;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(test)]
mod tests;
mod wav;

use self::capture::{RecordingBackend, StartRecordingRequest, StartedRecordingCapture};
use self::cpal_backend::CpalRecordingBackend;
use self::lifecycle::{RecorderLifecycle, RecordingSession};
use crate::live_preview::LivePreview;
use crate::recording_files::{check_pending_capacity, remove_recording};
use crate::recording_transcription::RecordingTranscriptionState;
use crate::transcription::AudioInput;
use serde::Serialize;
use std::fmt;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex, MutexGuard,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const RECORDING_LIMIT_MINUTES: [u64; 5] = [5, 10, 15, 30, 60];
pub(crate) const DEFAULT_RECORDING_LIMIT_MINUTES: u64 = RECORDING_LIMIT_MINUTES[2];
pub(crate) const MAX_RECORDING_DURATION: Duration =
    Duration::from_secs(RECORDING_LIMIT_MINUTES[RECORDING_LIMIT_MINUTES.len() - 1] * 60);
const DEFAULT_RECORDING_DURATION: Duration =
    Duration::from_secs(DEFAULT_RECORDING_LIMIT_MINUTES * 60);
const DEFAULT_RECORDING_DURATION_MS: u64 = DEFAULT_RECORDING_LIMIT_MINUTES * 60 * 1000;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecorderPhase {
    Idle,
    Starting,
    Recording,
    Stopping,
    Cancelling,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingLimitReason {
    Duration,
    FileSize,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecorderSnapshot {
    pub phase: RecorderPhase,
    pub active_session_id: Option<String>,
    pub input_device_name: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub input_peak: Option<u16>,
    pub remaining_ms: Option<u64>,
    pub max_duration_ms: u64,
    pub limit_reached: bool,
    pub limit_reason: Option<RecordingLimitReason>,
    pub last_completed_session_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInputDevice {
    pub name: String,
    pub label: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveRecordingSession {
    pub id: String,
    pub input_device_name: String,
    pub max_duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoppedRecording {
    pub session_id: String,
    pub audio_input: AudioInput,
    pub input_device_name: String,
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub file_size_bytes: u64,
    pub max_duration_ms: u64,
    pub limit_reached: bool,
    pub limit_reason: Option<RecordingLimitReason>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CancelledRecording {
    pub session_id: String,
    pub deleted_audio_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderTransition {
    Start,
    Stop,
    Cancel,
}

impl RecorderTransition {
    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecorderError {
    TransitionRejected {
        attempted: RecorderTransition,
        current_phase: RecorderPhase,
    },
    StateUnavailable,
    NoInputDevicesAvailable,
    InputDeviceNotFound {
        name: String,
    },
    InputDeviceEnumerationFailed {
        message: String,
    },
    SystemAudioQueryFailed {
        message: String,
    },
    InputDeviceNameUnavailable {
        message: String,
    },
    InputDeviceConfigUnavailable {
        device_name: String,
        message: String,
    },
    RecordingDirectoryCreateFailed {
        path: PathBuf,
        message: String,
    },
    RecordingFileCreateFailed {
        path: PathBuf,
        message: String,
    },
    AudioStreamBuildFailed {
        device_name: String,
        message: String,
    },
    AudioStreamStartFailed {
        device_name: String,
        message: String,
    },
    AudioStreamFailure {
        message: String,
    },
    UnsupportedSampleFormat {
        format: String,
    },
    RecordingFinalizeFailed {
        path: PathBuf,
        message: String,
    },
    RecordingDeleteFailed {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for RecorderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TransitionRejected {
                attempted,
                current_phase,
            } => write!(
                formatter,
                "cannot {} recorder while it is in the {:?} phase",
                attempted.name(),
                current_phase
            ),
            Self::StateUnavailable => formatter.write_str("recorder state is unavailable"),
            Self::NoInputDevicesAvailable => formatter.write_str("no microphones are available"),
            Self::InputDeviceNotFound { name } => {
                write!(formatter, "audio input device '{name}' was not found")
            }
            Self::InputDeviceEnumerationFailed { message } => {
                write!(
                    formatter,
                    "failed to enumerate audio input devices: {message}"
                )
            }
            Self::SystemAudioQueryFailed { message } => {
                write!(formatter, "failed to query system audio sources: {message}")
            }
            Self::InputDeviceNameUnavailable { message } => {
                write!(
                    formatter,
                    "failed to read audio input device name: {message}"
                )
            }
            Self::InputDeviceConfigUnavailable {
                device_name,
                message,
            } => write!(
                formatter,
                "failed to read default input config for '{device_name}': {message}"
            ),
            Self::RecordingDirectoryCreateFailed { path, message } => write!(
                formatter,
                "failed to create recording directory '{}': {message}",
                path.display()
            ),
            Self::RecordingFileCreateFailed { path, message } => write!(
                formatter,
                "failed to create recording file '{}': {message}",
                path.display()
            ),
            Self::AudioStreamBuildFailed {
                device_name,
                message,
            } => write!(
                formatter,
                "failed to build audio input stream for '{device_name}': {message}"
            ),
            Self::AudioStreamStartFailed {
                device_name,
                message,
            } => write!(
                formatter,
                "failed to start audio input stream for '{device_name}': {message}"
            ),
            Self::AudioStreamFailure { message } => {
                write!(formatter, "audio input stream failed: {message}")
            }
            Self::UnsupportedSampleFormat { format } => {
                write!(formatter, "unsupported input sample format: {format}")
            }
            Self::RecordingFinalizeFailed { path, message } => write!(
                formatter,
                "failed to finalize recording file '{}': {message}",
                path.display()
            ),
            Self::RecordingDeleteFailed { path, message } => write!(
                formatter,
                "failed to delete recording file '{}': {message}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for RecorderError {}

pub(crate) struct CompletedRecording {
    pub(crate) recording: StoppedRecording,
    pub(crate) transcription: Arc<tauri::async_runtime::Mutex<RecordingTranscriptionState>>,
}

pub struct RecorderService {
    lifecycle: Mutex<RecorderLifecycle>,
    next_session_number: AtomicU64,
    instance_id: String,
    recordings_dir: PathBuf,
    backend: Arc<dyn RecordingBackend>,
    default_recording_duration: Duration,
}

impl RecorderService {
    pub fn new(recordings_dir: PathBuf) -> Self {
        Self::with_backend_and_max_duration(
            recordings_dir,
            Arc::new(SystemRecordingBackend),
            DEFAULT_RECORDING_DURATION,
        )
    }

    fn with_backend_and_max_duration(
        recordings_dir: PathBuf,
        backend: Arc<dyn RecordingBackend>,
        default_recording_duration: Duration,
    ) -> Self {
        Self {
            lifecycle: Mutex::new(RecorderLifecycle::default()),
            next_session_number: AtomicU64::new(1),
            instance_id: format!(
                "{:x}-{:x}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
                std::process::id()
            ),
            recordings_dir,
            backend,
            default_recording_duration,
        }
    }

    pub fn snapshot(&self) -> Result<RecorderSnapshot, RecorderError> {
        self.snapshot_with_meter(false)
    }

    pub(crate) fn snapshot_with_meter(
        &self,
        sample_meter: bool,
    ) -> Result<RecorderSnapshot, RecorderError> {
        let mut lifecycle = self.lifecycle()?;
        let _ = lifecycle.refresh_recording()?;

        Ok(lifecycle.snapshot_with_meter(sample_meter))
    }

    pub fn list_input_devices(&self) -> Result<Vec<RecordingInputDevice>, RecorderError> {
        self.backend.list_input_devices()
    }

    pub fn start(
        &self,
        selected_device_name: Option<String>,
    ) -> Result<ActiveRecordingSession, RecorderError> {
        self.start_with_limit(selected_device_name, None, self.default_recording_duration)
    }

    pub(crate) fn start_with_limit(
        &self,
        selected_device_name: Option<String>,
        live_preview: Option<LivePreview>,
        max_duration: Duration,
    ) -> Result<ActiveRecordingSession, RecorderError> {
        if selected_device_name
            .as_ref()
            .is_some_and(|name| name.len() > 512 || name.chars().any(char::is_control))
        {
            return Err(RecorderError::InputDeviceNotFound {
                name: "invalid audio input identifier".into(),
            });
        }

        let session_id = format!(
            "recording-{}-{}",
            self.instance_id,
            self.next_session_number.fetch_add(1, Ordering::Relaxed)
        );

        let mut lifecycle = self.lifecycle()?;
        let _ = lifecycle.refresh_recording()?;
        if lifecycle.snapshot().phase != RecorderPhase::Idle {
            return Err(RecorderError::TransitionRejected {
                attempted: RecorderTransition::Start,
                current_phase: lifecycle.snapshot().phase,
            });
        }

        check_pending_capacity(&self.recordings_dir).map_err(|error| {
            RecorderError::RecordingDirectoryCreateFailed {
                path: self.recordings_dir.clone(),
                message: error.to_string(),
            }
        })?;
        let preferred = selected_device_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != "default");
        let devices = self.list_input_devices()?;
        let selected = resolve_input_device(&devices, preferred)?;
        let start_capture = |device: &RecordingInputDevice| {
            self.backend.start_capture(StartRecordingRequest {
                session_id: session_id.clone(),
                selected_device_name: device.name.clone(),
                recordings_dir: self.recordings_dir.clone(),
                max_duration,
                live_preview: live_preview.clone(),
            })
        };
        let started_capture = match start_capture(selected) {
            Err(
                error @ (RecorderError::InputDeviceNotFound { .. }
                | RecorderError::SystemAudioQueryFailed { .. }
                | RecorderError::InputDeviceEnumerationFailed { .. }
                | RecorderError::InputDeviceNameUnavailable { .. }
                | RecorderError::InputDeviceConfigUnavailable { .. }
                | RecorderError::AudioStreamBuildFailed { .. }
                | RecorderError::AudioStreamStartFailed { .. }),
            ) => {
                let Ok(devices) = self.list_input_devices() else {
                    return Err(error);
                };
                if devices.iter().any(|device| device.name == selected.name) {
                    return Err(error);
                }
                start_capture(resolve_input_device(&devices, preferred)?)?
            }
            result => result?,
        };
        let session = RecordingSession::new(session_id, started_capture, max_duration);

        lifecycle.begin_start(session)?;
        lifecycle.complete_start()
    }

    pub fn stop(&self) -> Result<StoppedRecording, RecorderError> {
        let mut lifecycle = self.lifecycle()?;
        lifecycle.refresh_recording()?;
        if let Some(completed) = &lifecycle.last_stopped_recording {
            return Ok(completed.recording.clone());
        }

        lifecycle.begin_stop()?;
        lifecycle.complete_stop()
    }

    pub(crate) fn completed_recording(
        &self,
        session_id: &str,
    ) -> Result<CompletedRecording, String> {
        self.lifecycle()
            .map_err(|error| error.to_string())?
            .last_stopped_recording
            .as_ref()
            .filter(|completed| completed.recording.session_id == session_id)
            .map(|completed| CompletedRecording {
                recording: completed.recording.clone(),
                transcription: completed.transcription.clone(),
            })
            .ok_or_else(|| "The completed recording is no longer available.".into())
    }

    pub(crate) fn discard_completed(&self, session_id: &str) -> Result<CancelledRecording, String> {
        let mut lifecycle = self.lifecycle().map_err(|error| error.to_string())?;
        let completed = lifecycle
            .last_stopped_recording
            .as_ref()
            .filter(|completed| completed.recording.session_id == session_id)
            .ok_or_else(|| "The completed recording is no longer available.".to_string())?;
        let path = completed.recording.audio_input.path.clone();
        let deleted_path = {
            let mut state = completed
                .transcription
                .try_lock()
                .map_err(|_| "Transcription is already running for this recording.")?;
            let existed = path.symlink_metadata().is_ok();
            remove_recording(&path)
                .map_err(|error| format!("failed to discard local recording: {error}"))?;
            state.discard();
            existed.then_some(path)
        };
        lifecycle.last_stopped_recording = None;
        Ok(CancelledRecording {
            session_id: session_id.to_string(),
            deleted_audio_path: deleted_path,
        })
    }

    pub fn cancel(&self) -> Result<CancelledRecording, RecorderError> {
        let mut lifecycle = self.lifecycle()?;
        let _ = lifecycle.refresh_recording()?;

        lifecycle.begin_cancel()?;
        lifecycle.complete_cancel()
    }

    fn lifecycle(&self) -> Result<MutexGuard<'_, RecorderLifecycle>, RecorderError> {
        self.lifecycle
            .lock()
            .map_err(|_| RecorderError::StateUnavailable)
    }
}

fn resolve_input_device<'a>(
    devices: &'a [RecordingInputDevice],
    preferred: Option<&str>,
) -> Result<&'a RecordingInputDevice, RecorderError> {
    devices
        .iter()
        .find(|device| Some(device.name.as_str()) == preferred)
        .or_else(|| devices.iter().find(|device| device.is_default))
        .or_else(|| devices.first())
        .ok_or(RecorderError::NoInputDevicesAvailable)
}

struct SystemRecordingBackend;

impl RecordingBackend for SystemRecordingBackend {
    fn list_input_devices(&self) -> Result<Vec<RecordingInputDevice>, RecorderError> {
        #[cfg(target_os = "linux")]
        if let Some(devices) = linux::input_devices() {
            return Ok(devices);
        }

        CpalRecordingBackend.list_input_devices()
    }

    fn start_capture(
        &self,
        request: StartRecordingRequest,
    ) -> Result<StartedRecordingCapture, RecorderError> {
        #[cfg(target_os = "linux")]
        if let Some(source) = linux::select_source(&request.selected_device_name)? {
            return linux::start_capture(request, source);
        }

        CpalRecordingBackend.start_capture(request)
    }
}
