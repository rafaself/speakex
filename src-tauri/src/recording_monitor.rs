use crate::live_preview::LivePreviewUpdate;
use crate::notifications::ShortcutHistoryWarning;
use crate::recorder::{RecorderPhase, RecorderService, RecorderSnapshot, RecordingInputDevice};
use crate::single_instance::SingleInstance;
use crate::tray;
use serde::Serialize;
use std::io;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime};

const EVENT: &str = "recording-updated";
const DEVICE_INTERVAL: Duration = Duration::from_secs(3);
const ACTIVE_INTERVAL: Duration = Duration::from_millis(160);

type InputDevices = Result<Vec<RecordingInputDevice>, String>;

#[derive(Clone, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
enum RecordingUpdate {
    Status(RecorderSnapshot),
    InputDevices(Vec<RecordingInputDevice>),
    InputDevicesError(String),
    CaptureError(String),
    ShortcutTranscriptionFinished(String),
    HistoryChanged,
    ShortcutHistoryWarning(ShortcutHistoryWarning),
    LivePreview(LivePreviewUpdate),
}

#[derive(Default)]
pub(crate) struct RecordingMonitor {
    worker: OnceLock<Thread>,
    stopped: AtomicBool,
    meter_enabled: AtomicBool,
    devices: Mutex<Option<InputDevices>>,
}

impl RecordingMonitor {
    pub(crate) fn start(app: &AppHandle) -> io::Result<()> {
        let app = app.clone();
        thread::Builder::new()
            .name("speakex-recorder-monitor".into())
            .spawn(move || {
                let monitor = app.state::<Self>();
                let _ = monitor.worker.set(thread::current());
                monitor.run(&app);
            })?;
        Ok(())
    }

    pub(crate) fn wake(&self) {
        if let Some(worker) = self.worker.get() {
            worker.unpark();
        }
    }

    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wake();
    }

    pub(crate) fn set_meter_enabled(&self, enabled: bool) {
        self.meter_enabled.store(enabled, Ordering::Relaxed);
        self.wake();
    }

    pub(crate) fn input_devices(&self, recorder: &RecorderService) -> InputDevices {
        self.devices
            .lock()
            .map_err(|_| "Recording devices are unavailable.")?
            .get_or_insert_with(|| query_devices(recorder))
            .clone()
    }

    fn refresh_devices(&self, recorder: &RecorderService) -> InputDevices {
        let mut devices = self
            .devices
            .lock()
            .map_err(|_| "Recording devices are unavailable.")?;
        let refreshed = query_devices(recorder);
        *devices = Some(refreshed.clone());
        refreshed
    }

    fn run(&self, app: &AppHandle) {
        let recorder = app.state::<RecorderService>();
        let instance = app.state::<SingleInstance>();
        let mut next_device_check = Instant::now();
        let mut last_devices = None;
        let mut last_status: Option<RecorderSnapshot> = None;
        let mut last_error = None;
        let mut last_tray_state = None;

        while !self.stopped.load(Ordering::Acquire) {
            if instance.take_activation_request() {
                let _ = tray::show_main_window(app);
            }
            let meter_visible = last_status
                .as_ref()
                .is_some_and(|status| status.phase == RecorderPhase::Recording)
                && self.meter_enabled.load(Ordering::Relaxed)
                && app
                    .get_webview_window(tray::MAIN_WINDOW_LABEL)
                    .is_some_and(|window| {
                        window.is_visible().unwrap_or(false)
                            && !window.is_minimized().unwrap_or(false)
                    });
            let status = match recorder.snapshot_with_meter(meter_visible) {
                Ok(status) => status,
                Err(error) => {
                    if last_error.as_ref() != Some(&error) {
                        emit(app, RecordingUpdate::CaptureError(error.to_string()));
                        last_error = Some(error);
                        continue;
                    }
                    thread::park_timeout(DEVICE_INTERVAL);
                    continue;
                }
            };
            last_error = None;
            let idle = status.phase == RecorderPhase::Idle;
            if last_status
                .as_ref()
                .is_none_or(|previous| status_changed(previous, &status))
            {
                emit(app, RecordingUpdate::Status(status.clone()));
            }

            if idle && Instant::now() >= next_device_check {
                let devices = if last_devices.is_none() {
                    self.input_devices(recorder.inner())
                } else {
                    self.refresh_devices(recorder.inner())
                };
                next_device_check = Instant::now() + DEVICE_INTERVAL;
                if last_devices.as_ref() != Some(&devices) {
                    emit(
                        app,
                        match &devices {
                            Ok(devices) => RecordingUpdate::InputDevices(devices.clone()),
                            Err(error) => RecordingUpdate::InputDevicesError(error.clone()),
                        },
                    );
                    last_devices = Some(devices);
                }
            }

            let input_available = last_devices
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .is_some_and(|devices| !devices.is_empty());
            let tray_state = (status.phase, input_available);
            if last_tray_state != Some(tray_state) {
                let _ = tray::sync_recording_menu(app, &status, input_available);
                last_tray_state = Some(tray_state);
            }
            last_status = Some(status);
            thread::park_timeout(if idle {
                next_device_check.saturating_duration_since(Instant::now())
            } else {
                ACTIVE_INTERVAL
            });
        }
    }
}

fn status_changed(previous: &RecorderSnapshot, next: &RecorderSnapshot) -> bool {
    next.input_peak.is_some()
        || previous.phase != next.phase
        || previous.active_session_id != next.active_session_id
        || previous.last_completed_session_id != next.last_completed_session_id
}

fn query_devices(recorder: &RecorderService) -> InputDevices {
    recorder
        .list_input_devices()
        .map_err(|error| format!("failed to list recording input devices: {error}"))
}

fn emit<R: Runtime>(app: &AppHandle<R>, event: RecordingUpdate) {
    let _ = app.emit(EVENT, event);
}

pub(crate) fn emit_live_preview<R: Runtime>(app: &AppHandle<R>, update: LivePreviewUpdate) {
    let _ = app.emit_to(
        tray::MAIN_WINDOW_LABEL,
        EVENT,
        RecordingUpdate::LivePreview(update),
    );
}

pub(crate) fn notify_shortcut_transcription_finished<R: Runtime>(
    app: &AppHandle<R>,
    session_id: String,
) {
    emit(
        app,
        RecordingUpdate::ShortcutTranscriptionFinished(session_id),
    );
}

pub(crate) fn notify_history_changed<R: Runtime>(app: &AppHandle<R>) {
    emit(app, RecordingUpdate::HistoryChanged);
}

pub(crate) fn emit_shortcut_history_warning<R: Runtime>(
    app: &AppHandle<R>,
    warning: ShortcutHistoryWarning,
) {
    emit(app, RecordingUpdate::ShortcutHistoryWarning(warning));
}
