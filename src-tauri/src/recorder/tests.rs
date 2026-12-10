use super::capture::{
    cleanup_unstarted_recording, RecordingRuntime, RuntimeCompletion, StartedRecordingCapture,
};
use super::lifecycle::{RecorderLifecycle, RecordingSession};
use super::wav::WavFileWriter;
use super::{
    ActiveRecordingSession, CancelledRecording, RecorderError, RecorderPhase, RecorderService,
    RecorderTransition, RecordingInputDevice, RecordingLimitReason, StoppedRecording,
    DEFAULT_RECORDING_DURATION, DEFAULT_RECORDING_DURATION_MS,
};
use crate::transcription::AudioInput;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU16, AtomicU64, Ordering},
    Arc, Mutex,
};

static NEXT_TEST_DIRECTORY_NUMBER: AtomicU64 = AtomicU64::new(1);

pub(super) struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    pub(super) fn new(name: &str) -> Self {
        let directory_number = NEXT_TEST_DIRECTORY_NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::current_dir()
            .expect("current dir should be available")
            .join("target")
            .join("test-artifacts")
            .join(format!("{name}-{directory_number}"));
        fs::create_dir_all(&path).expect("test directory should be created");
        let path = path.canonicalize().expect("canonical test directory path");

        Self { path }
    }

    pub(super) fn pending_recordings(&self) -> PathBuf {
        crate::recording_files::prepare_recording_directory(&self.path).unwrap()
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Default)]
struct FakeRecordingBackend {
    devices: Mutex<Vec<RecordingInputDevice>>,
    start_failure: Mutex<Option<(RecorderError, bool)>>,
    requested_duration: Mutex<Option<std::time::Duration>>,
    create_file_on_start: bool,
    file_size_bytes: u64,
    limit_reason_on_poll: Option<RecordingLimitReason>,
}

impl FakeRecordingBackend {
    fn with_devices(devices: Vec<RecordingInputDevice>) -> Self {
        Self {
            devices: Mutex::new(devices),
            start_failure: Mutex::new(None),
            requested_duration: Mutex::new(None),
            create_file_on_start: true,
            file_size_bytes: 9,
            limit_reason_on_poll: None,
        }
    }
}

impl super::RecordingBackend for FakeRecordingBackend {
    fn list_input_devices(&self) -> Result<Vec<RecordingInputDevice>, RecorderError> {
        Ok(self.devices.lock().unwrap().clone())
    }

    fn start_capture(
        &self,
        request: super::StartRecordingRequest,
    ) -> Result<StartedRecordingCapture, RecorderError> {
        *self.requested_duration.lock().unwrap() = Some(request.max_duration);
        let input_device_name = request.selected_device_name;
        let audio_path = request
            .recordings_dir
            .join(format!("{}.wav", request.session_id));

        fs::create_dir_all(&request.recordings_dir).expect("recording directory should exist");
        if self.create_file_on_start {
            let mut file = File::create_new(&audio_path).expect("recording file should be created");
            file.write_all(b"test-audio")
                .expect("recording file should be written");
        }

        if let Some((error, disconnect)) = self.start_failure.lock().unwrap().take() {
            if disconnect {
                self.devices
                    .lock()
                    .unwrap()
                    .retain(|device| device.name != input_device_name);
            }
            return Err(cleanup_unstarted_recording(&audio_path, error));
        }

        Ok(StartedRecordingCapture {
            audio_path: audio_path.clone(),
            input_device_name,
            sample_rate_hz: 16_000,
            channels: 1,
            runtime: Box::new(FakeRecordingRuntime {
                audio_path,
                input_peak: AtomicU16::new(1200),
                file_size_bytes: self.file_size_bytes,
                limit_reason_on_poll: self.limit_reason_on_poll,
                completion_reported: false,
            }),
        })
    }
}

struct FakeRecordingRuntime {
    audio_path: PathBuf,
    input_peak: AtomicU16,
    file_size_bytes: u64,
    limit_reason_on_poll: Option<RecordingLimitReason>,
    completion_reported: bool,
}

impl RecordingRuntime for FakeRecordingRuntime {
    fn take_input_peak(&self) -> u16 {
        self.input_peak.swap(0, Ordering::Relaxed)
    }

    fn finish(self: Box<Self>) -> Result<super::capture::FinishedRecordingArtifact, RecorderError> {
        Ok(super::capture::FinishedRecordingArtifact {
            file_size_bytes: self.file_size_bytes,
            limit_reason: None,
        })
    }

    fn cancel(
        self: Box<Self>,
    ) -> Result<super::capture::CancelledRecordingArtifact, RecorderError> {
        if self.audio_path.exists() {
            fs::remove_file(&self.audio_path).expect("recording file should be removed");
            Ok(super::capture::CancelledRecordingArtifact {
                deleted_audio_path: Some(self.audio_path.clone()),
            })
        } else {
            Ok(super::capture::CancelledRecordingArtifact {
                deleted_audio_path: None,
            })
        }
    }

    fn poll_completion(&mut self) -> Result<Option<RuntimeCompletion>, RecorderError> {
        if self.limit_reason_on_poll.is_some() && !self.completion_reported {
            self.completion_reported = true;

            return Ok(Some(RuntimeCompletion::Stopped(
                super::capture::FinishedRecordingArtifact {
                    file_size_bytes: self.file_size_bytes,
                    limit_reason: self.limit_reason_on_poll,
                },
            )));
        }

        Ok(None)
    }
}

fn recorder_service_for_tests(test_name: &str) -> (RecorderService, TestDirectory) {
    recorder_service_for_tests_with_backend(
        test_name,
        FakeRecordingBackend::with_devices(vec![RecordingInputDevice {
            name: "Default Test Microphone".to_string(),
            label: "Default Test Microphone".to_string(),
            is_default: true,
        }]),
        DEFAULT_RECORDING_DURATION,
    )
}

fn recorder_service_for_tests_with_backend(
    test_name: &str,
    backend: FakeRecordingBackend,
    max_recording_duration: std::time::Duration,
) -> (RecorderService, TestDirectory) {
    let test_directory = TestDirectory::new(test_name);
    let service = RecorderService::with_backend_and_max_duration(
        test_directory.pending_recordings(),
        Arc::new(backend),
        max_recording_duration,
    );

    (service, test_directory)
}

#[test]
fn recorder_service_lists_input_devices() {
    let (service, _test_directory) = recorder_service_for_tests("list-input-devices");

    let devices = service
        .list_input_devices()
        .expect("device listing should succeed");

    assert_eq!(
        devices,
        vec![RecordingInputDevice {
            name: "Default Test Microphone".to_string(),
            label: "Default Test Microphone".to_string(),
            is_default: true,
        }]
    );
}

fn test_input(name: &str, is_default: bool) -> RecordingInputDevice {
    RecordingInputDevice {
        name: name.into(),
        label: name.into(),
        is_default,
    }
}

#[test]
fn recording_prefers_the_saved_input_and_falls_back_in_device_order() {
    let backup = test_input("Backup", false);
    let built_in = test_input("Built-in", true);
    let usb = test_input("USB", false);
    let backend = Arc::new(FakeRecordingBackend::with_devices(vec![
        backup.clone(),
        built_in.clone(),
        usb.clone(),
    ]));
    let directory = TestDirectory::new("device-fallback");
    let service = RecorderService::with_backend_and_max_duration(
        directory.pending_recordings(),
        backend.clone(),
        DEFAULT_RECORDING_DURATION,
    );

    for (devices, expected) in [
        (vec![backup.clone(), built_in.clone(), usb.clone()], "USB"),
        (vec![backup.clone(), built_in], "Built-in"),
        (vec![backup.clone()], "Backup"),
        (vec![backup, usb], "USB"),
    ] {
        *backend.devices.lock().unwrap() = devices;
        assert_eq!(
            service.start(Some("USB".into())).unwrap().input_device_name,
            expected
        );
        service.cancel().unwrap();
    }
}

#[test]
fn recording_without_any_inputs_stays_idle() {
    let (service, _directory) = recorder_service_for_tests_with_backend(
        "no-inputs",
        FakeRecordingBackend::with_devices(vec![]),
        DEFAULT_RECORDING_DURATION,
    );

    assert_eq!(
        service.start(Some("USB".into())).unwrap_err(),
        RecorderError::NoInputDevicesAvailable
    );
    assert_eq!(service.snapshot().unwrap().phase, RecorderPhase::Idle);
    assert_eq!(fs::read_dir(&service.recordings_dir).unwrap().count(), 0);
}

#[test]
fn recording_retries_a_disconnected_input_after_cleaning_its_file() {
    let backend = FakeRecordingBackend::with_devices(vec![
        test_input("Built-in", true),
        test_input("USB", false),
    ]);
    *backend.start_failure.lock().unwrap() = Some((
        RecorderError::AudioStreamStartFailed {
            device_name: "USB".into(),
            message: "disconnected".into(),
        },
        true,
    ));
    let (service, _directory) = recorder_service_for_tests_with_backend(
        "disconnect-on-start",
        backend,
        DEFAULT_RECORDING_DURATION,
    );

    assert_eq!(
        service.start(Some("USB".into())).unwrap().input_device_name,
        "Built-in"
    );
    assert_eq!(fs::read_dir(&service.recordings_dir).unwrap().count(), 1);
    service.cancel().unwrap();
    assert_eq!(fs::read_dir(&service.recordings_dir).unwrap().count(), 0);
}

#[test]
fn recording_returns_the_startup_error_when_its_input_is_still_present() {
    let backend = FakeRecordingBackend::with_devices(vec![
        test_input("Built-in", true),
        test_input("USB", false),
    ]);
    let error = RecorderError::AudioStreamStartFailed {
        device_name: "USB".into(),
        message: "device is busy".into(),
    };
    *backend.start_failure.lock().unwrap() = Some((error.clone(), false));
    let (service, _directory) = recorder_service_for_tests_with_backend(
        "device-still-present",
        backend,
        DEFAULT_RECORDING_DURATION,
    );

    assert_eq!(service.start(Some("USB".into())).unwrap_err(), error);
    assert_eq!(service.snapshot().unwrap().phase, RecorderPhase::Idle);
    assert_eq!(fs::read_dir(&service.recordings_dir).unwrap().count(), 0);
}

#[test]
fn recorder_service_starts_and_reports_recording_state() {
    let (service, _test_directory) = recorder_service_for_tests("start-state");

    let session = service.start(None).expect("recorder should start");
    let snapshot = service.snapshot().expect("snapshot should succeed");

    assert!(session.id.starts_with("recording-"));
    assert_eq!(session.input_device_name, "Default Test Microphone");
    assert_eq!(snapshot.phase, RecorderPhase::Recording);
    assert_eq!(
        snapshot.active_session_id.as_deref(),
        Some(session.id.as_str())
    );
    assert_eq!(
        snapshot.input_device_name.as_deref(),
        Some("Default Test Microphone")
    );
    assert_eq!(snapshot.max_duration_ms, DEFAULT_RECORDING_DURATION_MS);
    assert!(!snapshot.limit_reached);
    assert_eq!(snapshot.last_completed_session_id, None);
    assert!(snapshot.elapsed_ms.is_some());
    assert!(snapshot.remaining_ms.is_some());
}

#[test]
fn lifecycle_snapshots_do_not_consume_the_audio_meter() {
    let (service, _test_directory) = recorder_service_for_tests("meter-snapshot");

    service.start(None).unwrap();
    assert_eq!(service.snapshot().unwrap().input_peak, None);
    assert_eq!(
        service.snapshot_with_meter(true).unwrap().input_peak,
        Some(1200)
    );
    assert_eq!(
        service.snapshot_with_meter(true).unwrap().input_peak,
        Some(0)
    );
}

#[test]
fn recorder_service_rejects_second_start_while_recording() {
    let (service, _test_directory) = recorder_service_for_tests("reject-second-start");

    service.start(None).expect("first start should succeed");
    let error = service.start(None).expect_err("second start should fail");

    assert_eq!(
        error,
        RecorderError::TransitionRejected {
            attempted: RecorderTransition::Start,
            current_phase: RecorderPhase::Recording,
        }
    );
}

#[test]
fn recorder_service_stop_returns_recording_metadata_and_keeps_audio_file() {
    let (service, test_directory) = recorder_service_for_tests("stop-recording");

    let session = service.start(None).expect("recorder should start");
    let stopped = service.stop().expect("stop should succeed");
    let snapshot = service.snapshot().expect("snapshot should succeed");

    assert_eq!(stopped.session_id, session.id);
    assert_eq!(stopped.audio_input.mime_type, "audio/wav");
    assert_eq!(stopped.input_device_name, "Default Test Microphone");
    assert_eq!(stopped.sample_rate_hz, 16_000);
    assert_eq!(stopped.channels, 1);
    assert_eq!(stopped.file_size_bytes, 9);
    assert!(!stopped.limit_reached);
    assert!(stopped.audio_input.path.exists());
    assert!(stopped
        .audio_input
        .path
        .starts_with(test_directory.path.as_path()));
    assert_eq!(snapshot.phase, RecorderPhase::Idle);
    assert_eq!(snapshot.active_session_id, None);
    assert_eq!(
        snapshot.last_completed_session_id.as_deref(),
        Some(session.id.as_str())
    );
    assert!(!snapshot.limit_reached);
}

#[test]
fn recorder_service_cancel_deletes_audio_file_and_returns_to_idle() {
    let (service, _test_directory) = recorder_service_for_tests("cancel-recording");

    let session = service.start(None).expect("recorder should start");
    let audio_path = service.recordings_dir.join(format!("{}.wav", session.id));
    let cancelled = service.cancel().expect("cancel should succeed");
    let snapshot = service.snapshot().expect("snapshot should succeed");

    assert_eq!(cancelled.session_id, session.id);
    assert_eq!(cancelled.deleted_audio_path.as_ref(), Some(&audio_path));
    assert!(!audio_path.exists());
    assert_eq!(snapshot.phase, RecorderPhase::Idle);
    assert_eq!(snapshot.active_session_id, None);
    assert_eq!(snapshot.last_completed_session_id, None);
    assert!(!snapshot.limit_reached);
}

#[test]
fn recorder_service_snapshot_reports_limit_status_after_auto_stop() {
    let backend = FakeRecordingBackend {
        limit_reason_on_poll: Some(RecordingLimitReason::Duration),
        ..FakeRecordingBackend::with_devices(vec![RecordingInputDevice {
            name: "Default Test Microphone".to_string(),
            label: "Default Test Microphone".to_string(),
            is_default: true,
        }])
    };
    let (service, _test_directory) = recorder_service_for_tests_with_backend(
        "limit-status",
        backend,
        std::time::Duration::from_millis(250),
    );

    let session = service.start(None).expect("recorder should start");
    let snapshot = service.snapshot().expect("snapshot should succeed");

    assert_eq!(snapshot.phase, RecorderPhase::Idle);
    assert_eq!(snapshot.active_session_id, None);
    assert_eq!(
        snapshot.input_device_name.as_deref(),
        Some("Default Test Microphone")
    );
    assert_eq!(snapshot.elapsed_ms, Some(250));
    assert_eq!(snapshot.remaining_ms, Some(0));
    assert_eq!(snapshot.max_duration_ms, 250);
    assert!(snapshot.limit_reached);
    assert_eq!(snapshot.limit_reason, Some(RecordingLimitReason::Duration));
    assert_eq!(
        snapshot.last_completed_session_id.as_deref(),
        Some(session.id.as_str())
    );
}

#[test]
fn recorder_pins_the_requested_limit_per_session() {
    let directory = TestDirectory::new("per-session-limit");
    let backend = Arc::new(FakeRecordingBackend::with_devices(vec![
        RecordingInputDevice {
            name: "Default Test Microphone".into(),
            label: "Default Test Microphone".into(),
            is_default: true,
        },
    ]));
    let service = RecorderService::with_backend_and_max_duration(
        directory.pending_recordings(),
        backend.clone(),
        DEFAULT_RECORDING_DURATION,
    );
    let limit = |minutes: u64| std::time::Duration::from_secs(minutes * 60);
    let first = service.start_with_limit(None, None, limit(30)).unwrap();
    assert_eq!(*backend.requested_duration.lock().unwrap(), Some(limit(30)));
    assert_eq!(first.max_duration_ms, 30 * 60 * 1000);
    assert_eq!(
        service.snapshot().unwrap().max_duration_ms,
        first.max_duration_ms
    );
    assert!(service.start_with_limit(None, None, limit(5)).is_err());
    assert_eq!(
        service.stop().unwrap().max_duration_ms,
        first.max_duration_ms
    );

    let next = service.start_with_limit(None, None, limit(5)).unwrap();
    assert_eq!(*backend.requested_duration.lock().unwrap(), Some(limit(5)));
    assert_eq!(next.max_duration_ms, 5 * 60 * 1000);
    assert_eq!(
        service.stop().unwrap().max_duration_ms,
        next.max_duration_ms
    );
}

#[test]
fn file_size_auto_stop_reports_actual_wav_duration() {
    let backend = FakeRecordingBackend {
        file_size_bytes: crate::recording_files::WAV_HEADER_BYTES + 16_000 * 2 * 3,
        limit_reason_on_poll: Some(RecordingLimitReason::FileSize),
        ..FakeRecordingBackend::with_devices(vec![RecordingInputDevice {
            name: "Default Test Microphone".into(),
            label: "Default Test Microphone".into(),
            is_default: true,
        }])
    };
    let (service, _directory) = recorder_service_for_tests_with_backend(
        "file-size-auto-stop",
        backend,
        DEFAULT_RECORDING_DURATION,
    );
    let limit = std::time::Duration::from_secs(60 * 60);
    let session = service.start_with_limit(None, None, limit).unwrap();
    let snapshot = service.snapshot().unwrap();
    assert_eq!(snapshot.phase, RecorderPhase::Idle);
    assert_eq!(snapshot.limit_reason, Some(RecordingLimitReason::FileSize));
    assert_eq!(snapshot.elapsed_ms, Some(3000));
    assert_eq!(snapshot.remaining_ms, Some(0));
    assert_eq!(snapshot.max_duration_ms, session.max_duration_ms);
    let stopped = service.stop().unwrap();
    assert_eq!(stopped.limit_reason, Some(RecordingLimitReason::FileSize));
    assert_eq!(stopped.audio_input.duration_ms, Some(3000));
    assert_eq!(stopped.max_duration_ms, session.max_duration_ms);
}

#[test]
fn recorder_service_stop_returns_auto_stopped_result_when_limit_was_reached() {
    let backend = FakeRecordingBackend {
        limit_reason_on_poll: Some(RecordingLimitReason::Duration),
        ..FakeRecordingBackend::with_devices(vec![RecordingInputDevice {
            name: "Default Test Microphone".to_string(),
            label: "Default Test Microphone".to_string(),
            is_default: true,
        }])
    };
    let (service, _test_directory) = recorder_service_for_tests_with_backend(
        "limit-stop",
        backend,
        std::time::Duration::from_millis(250),
    );

    let session = service.start(None).expect("recorder should start");
    // Tray/status polling can observe the auto-stop before the UI asks for its result.
    assert_eq!(service.snapshot().unwrap().phase, RecorderPhase::Idle);
    let stopped = service.stop().expect("stop should return auto-stop result");

    assert_eq!(stopped.session_id, session.id);
    assert_eq!(stopped.audio_input.duration_ms, Some(250));
    assert!(stopped.limit_reached);
    assert!(stopped.audio_input.path.exists());
}

#[test]
fn repeated_stop_returns_the_same_audio_for_tray_and_frontend() {
    let (service, _directory) = recorder_service_for_tests("repeated-stop");
    let session = service.start(None).unwrap();
    let first = service.stop().unwrap();
    assert_eq!(
        service.snapshot().unwrap().last_completed_session_id,
        Some(session.id)
    );
    assert_eq!(service.stop().unwrap(), first);
}

#[test]
fn completed_recording_lookup_uses_the_latest_finished_session() {
    let (service, _directory) = recorder_service_for_tests("completed-authorization");
    let active = service.start(None).unwrap();
    assert!(service.completed_recording(&active.id).is_err());

    let stopped = service.stop().unwrap();
    assert_eq!(
        service.completed_recording(&active.id).unwrap().recording,
        stopped
    );
    assert!(service.completed_recording("../recording-1.wav").is_err());
    assert!(service.completed_recording("not-a-recording").is_err());

    service.start(None).unwrap();
    assert!(service.completed_recording(&active.id).is_err());
}

#[test]
fn lifecycle_scaffolds_start_stop_and_cancel_phases_explicitly() {
    let test_directory = TestDirectory::new("lifecycle-scaffold");
    let mut lifecycle = RecorderLifecycle::default();

    lifecycle
        .begin_start(build_recording_session(
            "recording-42",
            test_directory.path.as_path(),
            "Lifecycle Microphone",
        ))
        .expect("begin start should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Starting);

    lifecycle
        .complete_start()
        .expect("complete start should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Recording);

    lifecycle.begin_stop().expect("begin stop should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Stopping);

    lifecycle
        .complete_stop()
        .expect("complete stop should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Idle);

    lifecycle
        .begin_start(build_recording_session(
            "recording-43",
            test_directory.path.as_path(),
            "Lifecycle Microphone",
        ))
        .expect("begin start should succeed");
    lifecycle
        .complete_start()
        .expect("complete start should succeed");

    lifecycle
        .begin_cancel()
        .expect("begin cancel should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Cancelling);

    lifecycle
        .complete_cancel()
        .expect("complete cancel should succeed");
    assert_eq!(lifecycle.snapshot().phase, RecorderPhase::Idle);
}

#[test]
fn lifecycle_rejects_stop_without_active_recording() {
    let mut lifecycle = RecorderLifecycle::default();

    let error = lifecycle.begin_stop().expect_err("stop should fail");

    assert_eq!(
        error,
        RecorderError::TransitionRejected {
            attempted: RecorderTransition::Stop,
            current_phase: RecorderPhase::Idle,
        }
    );
}

#[test]
fn wav_file_writer_persists_pcm_header_and_sample_bytes() {
    let test_directory = TestDirectory::new("wav-writer");
    let audio_path = test_directory.path.join("recording.wav");

    let mut writer = WavFileWriter::create(
        &audio_path,
        8_000,
        1,
        DEFAULT_RECORDING_DURATION,
        Arc::default(),
    )
    .expect("writer should be created");
    writer
        .write_samples(&[0, i16::MAX, i16::MIN])
        .expect("samples should be written");
    let file_size = writer
        .finalize(&audio_path)
        .expect("writer should finalize");
    let bytes = fs::read(&audio_path).expect("audio file should be readable");

    assert_eq!(file_size, bytes.len() as u64);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 6);
    assert_eq!(bytes.len(), 44 + 6);
}

fn build_recording_session(
    id: &str,
    recordings_dir: &Path,
    input_device_name: &str,
) -> RecordingSession {
    let audio_path = recordings_dir.join(format!("{id}.wav"));
    let mut file = File::create(&audio_path).expect("session recording file should be created");
    file.write_all(b"audio")
        .expect("session recording file should be written");

    RecordingSession::new(
        id.to_string(),
        StartedRecordingCapture {
            audio_path,
            input_device_name: input_device_name.to_string(),
            sample_rate_hz: 44_100,
            channels: 1,
            runtime: Box::new(FakeRecordingRuntime {
                audio_path: recordings_dir.join(format!("{id}.wav")),
                input_peak: AtomicU16::new(0),
                file_size_bytes: 5,
                limit_reason_on_poll: None,
                completion_reported: false,
            }),
        },
        DEFAULT_RECORDING_DURATION,
    )
}

#[allow(dead_code)]
fn _assert_result_types(
    _active: ActiveRecordingSession,
    _stopped: StoppedRecording,
    _cancelled: CancelledRecording,
    _audio_input: AudioInput,
) {
}
