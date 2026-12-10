use super::capture::{
    cleanup_unstarted_recording, start_threaded_capture, CancelledRecordingArtifact,
    CaptureThreadCommand, CaptureThreadResult, FinishedRecordingArtifact, RecordingBackend,
    StartRecordingRequest, StartedRecordingCapture, ThreadChannels,
};
use super::wav::WavFileWriter;
use super::{RecorderError, RecordingInputDevice};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat, Stream, StreamConfig, SupportedStreamConfig,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub(super) struct CpalRecordingBackend;

impl CpalRecordingBackend {
    fn host(&self) -> cpal::Host {
        cpal::default_host()
    }

    fn build_capture(
        &self,
        request: StartRecordingRequest,
    ) -> Result<StartedRecordingCapture, RecorderError> {
        let host = self.host();
        let selected_device = select_input_device(&host, &request.selected_device_name)?;
        let input_device_name = read_device_name(&selected_device)?;
        let supported_config = selected_device.default_input_config().map_err(|error| {
            RecorderError::InputDeviceConfigUnavailable {
                device_name: input_device_name.clone(),
                message: error.to_string(),
            }
        })?;
        let sample_rate_hz = supported_config.sample_rate().0;
        let channels = supported_config.channels();

        let device_name = input_device_name.clone();
        start_threaded_capture(
            request,
            input_device_name,
            sample_rate_hz,
            channels,
            move |path, limit, io| {
                run_capture_thread(path, device_name, limit, io);
            },
        )
    }
}

impl RecordingBackend for CpalRecordingBackend {
    fn list_input_devices(&self) -> Result<Vec<RecordingInputDevice>, RecorderError> {
        let host = self.host();
        let default_device = host.default_input_device();
        let default_name = default_device
            .as_ref()
            .and_then(|device| read_device_name(device).ok());
        let mut devices = host
            .input_devices()
            .map_err(|error| RecorderError::InputDeviceEnumerationFailed {
                message: error.to_string(),
            })?
            .filter_map(|device| read_device_name(&device).ok())
            .map(|name| RecordingInputDevice {
                is_default: default_name.as_deref() == Some(name.as_str()),
                label: name.clone(),
                name,
            })
            .collect::<Vec<_>>();

        if let Some(name) = default_name.filter(|_| {
            !devices.iter().any(|device| device.is_default)
                && default_device.is_some_and(|device| device.default_input_config().is_ok())
        }) {
            devices.insert(
                0,
                RecordingInputDevice {
                    label: name.clone(),
                    name,
                    is_default: true,
                },
            );
        }

        Ok(devices)
    }

    fn start_capture(
        &self,
        request: StartRecordingRequest,
    ) -> Result<StartedRecordingCapture, RecorderError> {
        self.build_capture(request)
    }
}

struct CaptureSharedState {
    writer: Option<WavFileWriter>,
    stream_error: Option<String>,
}

impl CaptureSharedState {
    fn new(writer: WavFileWriter) -> Self {
        Self {
            writer: Some(writer),
            stream_error: None,
        }
    }
}

fn run_capture_thread(
    audio_path: PathBuf,
    input_device_name: String,
    max_duration: Duration,
    channels: ThreadChannels,
) {
    let ThreadChannels {
        startup: startup_sender,
        control: control_receiver,
        result: result_sender,
        input_peak,
        preview_input,
    } = channels;
    let mut file_created = false;
    let setup_result = (|| -> Result<(Stream, Arc<Mutex<CaptureSharedState>>), RecorderError> {
        let host = cpal::default_host();
        let device = select_input_device(&host, &input_device_name)?;
        let supported_config = device.default_input_config().map_err(|error| {
            RecorderError::InputDeviceConfigUnavailable {
                device_name: input_device_name.clone(),
                message: error.to_string(),
            }
        })?;
        let writer = WavFileWriter::create(
            &audio_path,
            supported_config.sample_rate().0,
            supported_config.channels(),
            max_duration,
            input_peak,
        )?
        .with_preview(preview_input);
        file_created = true;
        let shared_state = Arc::new(Mutex::new(CaptureSharedState::new(writer)));
        let stream = build_input_stream(
            &device,
            &supported_config,
            shared_state.clone(),
            &input_device_name,
        )?;
        stream
            .play()
            .map_err(|error| RecorderError::AudioStreamStartFailed {
                device_name: input_device_name.clone(),
                message: error.to_string(),
            })?;

        Ok((stream, shared_state))
    })();

    let (stream, shared_state) = match setup_result {
        Ok(value) => value,
        Err(error) => {
            let error = if file_created {
                cleanup_unstarted_recording(&audio_path, error)
            } else {
                error
            };
            let _ = startup_sender.send(Err(error));
            return;
        }
    };

    if startup_sender.send(Ok(())).is_err() {
        drop(stream);
        let _ = cancel_capture_file(&audio_path, &shared_state);
        return;
    }

    let deadline = Instant::now() + max_duration;
    let (command, limit_reached) = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break (CaptureThreadCommand::Stop, true);
        }
        match control_receiver.recv_timeout(remaining.min(Duration::from_millis(100))) {
            Ok(command) => break (command, false),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break (CaptureThreadCommand::Cancel, false)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if shared_state.lock().is_ok_and(|state| {
                    state.stream_error.is_some()
                        || state.writer.as_ref().is_some_and(WavFileWriter::at_limit)
                }) {
                    break (CaptureThreadCommand::Stop, false);
                }
            }
        }
    };
    drop(stream);

    let result = match command {
        CaptureThreadCommand::Stop => {
            finalize_capture_file(&audio_path, &shared_state, limit_reached)
                .map(CaptureThreadResult::Stopped)
        }
        CaptureThreadCommand::Cancel => {
            cancel_capture_file(&audio_path, &shared_state).map(CaptureThreadResult::Cancelled)
        }
    };

    let _ = result_sender.send(result);
}

fn finalize_capture_file(
    audio_path: &Path,
    shared_state: &Arc<Mutex<CaptureSharedState>>,
    limit_reached: bool,
) -> Result<FinishedRecordingArtifact, RecorderError> {
    let mut capture_state = shared_state
        .lock()
        .map_err(|_| RecorderError::StateUnavailable)?;
    let stream_error = capture_state.stream_error.take();
    let writer =
        capture_state
            .writer
            .take()
            .ok_or_else(|| RecorderError::RecordingFinalizeFailed {
                path: audio_path.to_path_buf(),
                message: "recording writer is unavailable".to_string(),
            })?;
    drop(capture_state);

    let captured_to_limit = writer.at_limit();
    let artifact = writer.finish(audio_path, limit_reached)?;

    if let Some(message) = stream_error.filter(|_| !captured_to_limit) {
        let _ = fs::remove_file(audio_path);
        return Err(RecorderError::AudioStreamFailure { message });
    }

    Ok(artifact)
}

fn cancel_capture_file(
    audio_path: &Path,
    shared_state: &Arc<Mutex<CaptureSharedState>>,
) -> Result<CancelledRecordingArtifact, RecorderError> {
    let mut capture_state = shared_state
        .lock()
        .map_err(|_| RecorderError::StateUnavailable)?;
    capture_state.writer.take();
    drop(capture_state);

    match fs::remove_file(audio_path) {
        Ok(()) => Ok(CancelledRecordingArtifact {
            deleted_audio_path: Some(audio_path.to_path_buf()),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(CancelledRecordingArtifact {
            deleted_audio_path: None,
        }),
        Err(error) => Err(RecorderError::RecordingDeleteFailed {
            path: audio_path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn select_input_device(host: &cpal::Host, name: &str) -> Result<cpal::Device, RecorderError> {
    let has_name =
        |device: &cpal::Device| read_device_name(device).is_ok_and(|value| value == name);
    if let Some(device) = host.default_input_device().filter(has_name) {
        return Ok(device);
    }

    host.input_devices()
        .map_err(|error| RecorderError::InputDeviceEnumerationFailed {
            message: error.to_string(),
        })?
        .find(has_name)
        .ok_or_else(|| RecorderError::InputDeviceNotFound {
            name: name.to_owned(),
        })
}

fn read_device_name(device: &cpal::Device) -> Result<String, RecorderError> {
    device
        .name()
        .map_err(|error| RecorderError::InputDeviceNameUnavailable {
            message: error.to_string(),
        })
}

fn build_input_stream(
    device: &cpal::Device,
    supported_config: &SupportedStreamConfig,
    shared_state: Arc<Mutex<CaptureSharedState>>,
    device_name: &str,
) -> Result<Stream, RecorderError> {
    let stream_config: StreamConfig = supported_config.clone().into();

    match supported_config.sample_format() {
        SampleFormat::I8 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: i8| {
                i16::from(sample) << 8
            })
        }
        SampleFormat::I16 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: i16| sample)
        }
        SampleFormat::I32 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: i32| {
                (sample >> 16) as i16
            })
        }
        SampleFormat::I64 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: i64| {
                (sample >> 48) as i16
            })
        }
        SampleFormat::U8 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: u8| {
                (i16::from(sample) - 128) << 8
            })
        }
        SampleFormat::U16 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: u16| {
                (i32::from(sample) - 32_768) as i16
            })
        }
        SampleFormat::U32 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: u32| {
                ((sample >> 16) as i32 - 32_768) as i16
            })
        }
        SampleFormat::U64 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: u64| {
                ((sample >> 48) as i64 - 32_768) as i16
            })
        }
        SampleFormat::F32 => {
            build_typed_input_stream(device, &stream_config, shared_state, |sample: f32| {
                float_sample_to_i16(sample as f64)
            })
        }
        SampleFormat::F64 => {
            build_typed_input_stream(device, &stream_config, shared_state, float_sample_to_i16)
        }
        sample_format => Err(RecorderError::UnsupportedSampleFormat {
            format: format!("{sample_format:?}"),
        }),
    }
    .map_err(|error| match error {
        RecorderError::UnsupportedSampleFormat { .. } => error,
        other => RecorderError::AudioStreamBuildFailed {
            device_name: device_name.to_string(),
            message: other.to_string(),
        },
    })
}

fn build_typed_input_stream<T, F>(
    device: &cpal::Device,
    stream_config: &StreamConfig,
    shared_state: Arc<Mutex<CaptureSharedState>>,
    convert_sample: F,
) -> Result<Stream, RecorderError>
where
    T: cpal::SizedSample,
    F: Fn(T) -> i16 + Send + Sync + Copy + 'static,
{
    let error_state = shared_state.clone();
    device
        .build_input_stream(
            stream_config,
            move |data: &[T], _| {
                write_input_samples(data, &shared_state, convert_sample);
            },
            move |error| {
                if let Ok(mut capture_state) = error_state.lock() {
                    if capture_state.stream_error.is_none() {
                        capture_state.stream_error = Some(error.to_string());
                    }
                }
            },
            None,
        )
        .map_err(|error| RecorderError::AudioStreamFailure {
            message: error.to_string(),
        })
}

fn write_input_samples<T, F>(
    data: &[T],
    shared_state: &Arc<Mutex<CaptureSharedState>>,
    convert_sample: F,
) where
    T: Copy,
    F: Fn(T) -> i16,
{
    if let Ok(mut capture_state) = shared_state.lock() {
        if capture_state.stream_error.is_some() {
            return;
        }

        let Some(writer) = capture_state.writer.as_mut() else {
            return;
        };
        if writer.at_limit() {
            return;
        }

        let pcm_samples = data.iter().copied().map(convert_sample).collect::<Vec<_>>();
        if let Err(error) = writer.write_samples(&pcm_samples) {
            capture_state.stream_error = Some(error.to_string());
        }
    }
}

fn float_sample_to_i16(sample: f64) -> i16 {
    let clamped = sample.clamp(-1.0, 1.0);
    (clamped * f64::from(i16::MAX)).round() as i16
}
