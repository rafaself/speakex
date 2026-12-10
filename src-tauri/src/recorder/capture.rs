use super::{RecorderError, RecordingInputDevice, RecordingLimitReason};
use crate::live_preview::{LivePreview, PreviewInput, PreviewWorker};
use crate::recording_files::remove_recording;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU16, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub(super) struct StartRecordingRequest {
    pub(super) session_id: String,
    pub(super) selected_device_name: String,
    pub(super) recordings_dir: PathBuf,
    pub(super) max_duration: Duration,
    pub(super) live_preview: Option<LivePreview>,
}

pub(super) struct StartedRecordingCapture {
    pub(super) audio_path: PathBuf,
    pub(super) input_device_name: String,
    pub(super) sample_rate_hz: u32,
    pub(super) channels: u16,
    pub(super) runtime: Box<dyn RecordingRuntime>,
}

pub(super) struct FinishedRecordingArtifact {
    pub(super) file_size_bytes: u64,
    pub(super) limit_reason: Option<RecordingLimitReason>,
}

pub(super) struct CancelledRecordingArtifact {
    pub(super) deleted_audio_path: Option<PathBuf>,
}

pub(super) trait RecordingRuntime: Send {
    fn take_input_peak(&self) -> u16;
    fn finish(self: Box<Self>) -> Result<FinishedRecordingArtifact, RecorderError>;
    fn cancel(self: Box<Self>) -> Result<CancelledRecordingArtifact, RecorderError>;
    fn poll_completion(&mut self) -> Result<Option<RuntimeCompletion>, RecorderError>;
}

pub(super) enum RuntimeCompletion {
    Stopped(FinishedRecordingArtifact),
    Cancelled,
}

pub(super) trait RecordingBackend: Send + Sync {
    fn list_input_devices(&self) -> Result<Vec<RecordingInputDevice>, RecorderError>;
    fn start_capture(
        &self,
        request: StartRecordingRequest,
    ) -> Result<StartedRecordingCapture, RecorderError>;
}

pub(super) struct ThreadChannels {
    pub(super) startup: SyncSender<Result<(), RecorderError>>,
    pub(super) control: Receiver<CaptureThreadCommand>,
    pub(super) result: SyncSender<Result<CaptureThreadResult, RecorderError>>,
    pub(super) input_peak: Arc<AtomicU16>,
    pub(super) preview_input: Option<PreviewInput>,
}

pub(super) fn start_threaded_capture(
    request: StartRecordingRequest,
    input_device_name: String,
    sample_rate_hz: u32,
    channels: u16,
    capture: impl FnOnce(PathBuf, Duration, ThreadChannels) + Send + 'static,
) -> Result<StartedRecordingCapture, RecorderError> {
    fs::create_dir_all(&request.recordings_dir).map_err(|error| {
        RecorderError::RecordingDirectoryCreateFailed {
            path: request.recordings_dir.clone(),
            message: error.to_string(),
        }
    })?;

    let audio_path = request
        .recordings_dir
        .join(format!("{}.wav", request.session_id));
    let (control_sender, control_receiver) = mpsc::sync_channel(1);
    let (result_sender, result_receiver) = mpsc::sync_channel(1);
    let (startup_sender, startup_receiver) = mpsc::sync_channel(1);
    let thread_audio_path = audio_path.clone();
    let input_peak = Arc::new(AtomicU16::new(0));
    let capture_peak = input_peak.clone();
    let (preview_worker, preview_input) = request
        .live_preview
        .and_then(|config| PreviewWorker::spawn(config, request.session_id.clone()).ok())
        .map_or((None, None), |(worker, input)| (Some(worker), Some(input)));
    let join_handle = thread::Builder::new()
        .name(format!("recorder-{}", request.session_id))
        .spawn(move || {
            capture(
                thread_audio_path,
                request.max_duration,
                ThreadChannels {
                    startup: startup_sender,
                    control: control_receiver,
                    result: result_sender,
                    input_peak: capture_peak,
                    preview_input,
                },
            );
        })
        .map_err(|error| RecorderError::AudioStreamStartFailed {
            device_name: input_device_name.clone(),
            message: error.to_string(),
        })?;

    match startup_receiver.recv() {
        Ok(Ok(())) => {
            if let Some(worker) = &preview_worker {
                worker.arm();
            }
            Ok(StartedRecordingCapture {
                audio_path,
                input_device_name,
                sample_rate_hz,
                channels,
                runtime: Box::new(ThreadRecordingRuntime {
                    control_sender,
                    result_receiver,
                    join_handle: Some(join_handle),
                    input_peak,
                    preview_worker,
                }),
            })
        }
        Ok(Err(error)) => {
            let _ = join_handle.join();
            Err(error)
        }
        Err(_) => {
            let _ = join_handle.join();
            Err(RecorderError::AudioStreamStartFailed {
                device_name: input_device_name,
                message: "recording thread did not report startup status".to_string(),
            })
        }
    }
}

struct ThreadRecordingRuntime {
    control_sender: SyncSender<CaptureThreadCommand>,
    result_receiver: Receiver<Result<CaptureThreadResult, RecorderError>>,
    join_handle: Option<JoinHandle<()>>,
    input_peak: Arc<AtomicU16>,
    preview_worker: Option<PreviewWorker>,
}

pub(super) enum CaptureThreadCommand {
    Stop,
    Cancel,
}

pub(super) enum CaptureThreadResult {
    Stopped(FinishedRecordingArtifact),
    Cancelled(CancelledRecordingArtifact),
}

impl ThreadRecordingRuntime {
    fn finish_inner(&mut self) -> Result<FinishedRecordingArtifact, RecorderError> {
        if let Some(result) = self.try_receive_ready_result()? {
            match result {
                CaptureThreadResult::Stopped(artifact) => Ok(artifact),
                CaptureThreadResult::Cancelled(_) => Err(RecorderError::AudioStreamFailure {
                    message: "recording thread returned an unexpected cancel result".to_string(),
                }),
            }
        } else {
            match self.control_sender.send(CaptureThreadCommand::Stop) {
                Ok(()) => {}
                Err(_) => return self.receive_result_after_shutdown(),
            }

            match self.receive_result()? {
                CaptureThreadResult::Stopped(artifact) => Ok(artifact),
                CaptureThreadResult::Cancelled(_) => Err(RecorderError::AudioStreamFailure {
                    message: "recording thread returned an unexpected cancel result".to_string(),
                }),
            }
        }
    }

    fn cancel_inner(&mut self) -> Result<CancelledRecordingArtifact, RecorderError> {
        if let Some(result) = self.try_receive_ready_result()? {
            match result {
                CaptureThreadResult::Cancelled(artifact) => Ok(artifact),
                CaptureThreadResult::Stopped(_) => Err(RecorderError::AudioStreamFailure {
                    message: "recording thread returned an unexpected stop result".to_string(),
                }),
            }
        } else {
            self.control_sender
                .send(CaptureThreadCommand::Cancel)
                .map_err(|_| RecorderError::AudioStreamFailure {
                    message: "recording thread is unavailable".to_string(),
                })?;

            match self.receive_result()? {
                CaptureThreadResult::Cancelled(artifact) => Ok(artifact),
                CaptureThreadResult::Stopped(_) => Err(RecorderError::AudioStreamFailure {
                    message: "recording thread returned an unexpected stop result".to_string(),
                }),
            }
        }
    }

    fn join_thread(&mut self) -> Result<(), RecorderError> {
        if let Some(join_handle) = self.join_handle.take() {
            join_handle
                .join()
                .map_err(|_| RecorderError::AudioStreamFailure {
                    message: "recording thread panicked".to_string(),
                })?;
        }

        Ok(())
    }

    fn try_receive_ready_result(&mut self) -> Result<Option<CaptureThreadResult>, RecorderError> {
        match self.result_receiver.try_recv() {
            Ok(result) => {
                self.join_thread()?;
                result.map(Some)
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                self.join_thread()?;
                Err(RecorderError::AudioStreamFailure {
                    message: "recording thread stopped before returning a result".to_string(),
                })
            }
        }
    }

    fn receive_result(&mut self) -> Result<CaptureThreadResult, RecorderError> {
        let result =
            self.result_receiver
                .recv()
                .map_err(|_| RecorderError::AudioStreamFailure {
                    message: "recording thread stopped before returning a result".to_string(),
                })?;
        self.join_thread()?;

        result
    }

    fn receive_result_after_shutdown(
        &mut self,
    ) -> Result<FinishedRecordingArtifact, RecorderError> {
        match self.receive_result()? {
            CaptureThreadResult::Stopped(artifact) => Ok(artifact),
            CaptureThreadResult::Cancelled(_) => Err(RecorderError::AudioStreamFailure {
                message: "recording thread returned an unexpected cancel result".to_string(),
            }),
        }
    }
}

impl RecordingRuntime for ThreadRecordingRuntime {
    fn take_input_peak(&self) -> u16 {
        self.input_peak.swap(0, Ordering::Relaxed)
    }

    fn finish(mut self: Box<Self>) -> Result<FinishedRecordingArtifact, RecorderError> {
        if let Some(worker) = &self.preview_worker {
            worker.stop();
        }
        self.finish_inner()
    }

    fn cancel(mut self: Box<Self>) -> Result<CancelledRecordingArtifact, RecorderError> {
        if let Some(worker) = &self.preview_worker {
            worker.stop();
        }
        self.cancel_inner()
    }

    fn poll_completion(&mut self) -> Result<Option<RuntimeCompletion>, RecorderError> {
        let result = self.try_receive_ready_result();
        if !matches!(&result, Ok(None)) {
            drop(self.preview_worker.take());
        }
        result.map(|result| {
            result.map(|value| match value {
                CaptureThreadResult::Stopped(artifact) => RuntimeCompletion::Stopped(artifact),
                CaptureThreadResult::Cancelled(_) => RuntimeCompletion::Cancelled,
            })
        })
    }
}

pub(super) fn cleanup_unstarted_recording(
    path: &Path,
    startup_error: RecorderError,
) -> RecorderError {
    match remove_recording(path) {
        Ok(()) => startup_error,
        Err(error) => RecorderError::RecordingDeleteFailed {
            path: path.to_owned(),
            message: error.to_string(),
        },
    }
}
