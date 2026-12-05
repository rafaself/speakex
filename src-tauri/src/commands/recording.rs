use crate::recorder::{
    ActiveRecordingSession, CancelledRecording, RecorderError, RecorderService, RecorderSnapshot,
    RecordingInputDevice, StoppedRecording,
};
use crate::recording_control::{self, StartRecordingError};
use crate::recording_monitor::RecordingMonitor;
use crate::tray;
use tauri::{AppHandle, Manager, State, WebviewWindow};

#[tauri::command]
pub async fn list_recording_input_devices(
    app: AppHandle,
) -> Result<Vec<RecordingInputDevice>, String> {
    let handle = app.clone();
    recorder_task(app, move |service| {
        handle.state::<RecordingMonitor>().input_devices(service)
    })
    .await
}

#[tauri::command]
pub async fn start_recording(
    window: WebviewWindow,
    live_preview: bool,
) -> Result<ActiveRecordingSession, StartRecordingError> {
    let preview_requested = window.label() == tray::MAIN_WINDOW_LABEL && live_preview;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = recording_control::start_with_preview(&app, preview_requested);
        app.state::<RecordingMonitor>().wake();
        result
    })
    .await
    .map_err(|_| StartRecordingError::capture("Recorder worker stopped unexpectedly."))?
}

#[tauri::command]
pub async fn get_recording_status(app: AppHandle) -> Result<RecorderSnapshot, String> {
    recorder_task(app, |service| {
        service.snapshot().map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub fn set_recording_meter_enabled(
    window: WebviewWindow,
    monitor: State<'_, RecordingMonitor>,
    enabled: bool,
) {
    if window.label() == tray::MAIN_WINDOW_LABEL {
        monitor.set_meter_enabled(enabled);
    }
}

#[tauri::command]
pub fn get_completed_recording(
    session_id: String,
    recorder: State<'_, RecorderService>,
) -> Result<StoppedRecording, String> {
    recorder
        .completed_recording(&session_id)
        .map(|completed| completed.recording)
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<StoppedRecording, String> {
    let result = recording_transition(app.clone(), "stop", RecorderService::stop).await?;
    crate::shortcut_flow::clear_external_recording(&app, &result.session_id);
    Ok(result)
}

#[tauri::command]
pub async fn cancel_recording(app: AppHandle) -> Result<CancelledRecording, String> {
    let result = recording_transition(app.clone(), "cancel", RecorderService::cancel).await?;
    crate::shortcut_flow::clear_external_recording(&app, &result.session_id);
    Ok(result)
}

#[tauri::command]
pub async fn discard_completed_recording(
    app: AppHandle,
    session_id: String,
) -> Result<CancelledRecording, String> {
    let tray_app = app.clone();
    recorder_task(app, move |service| {
        let result = service.discard_completed(&session_id);
        tray_app.state::<RecordingMonitor>().wake();
        result
    })
    .await
}

async fn recording_transition<T: Send + 'static>(
    app: AppHandle,
    action: &'static str,
    operation: impl FnOnce(&RecorderService) -> Result<T, RecorderError> + Send + 'static,
) -> Result<T, String> {
    let tray_app = app.clone();
    recorder_task(app, move |service| {
        let result =
            operation(service).map_err(|error| format!("failed to {action} recording: {error}"));
        tray_app.state::<RecordingMonitor>().wake();
        result
    })
    .await
}

async fn recorder_task<T: Send + 'static>(
    app: AppHandle,
    operation: impl FnOnce(&RecorderService) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || operation(app.state::<RecorderService>().inner()))
        .await
        .map_err(|_| "Recorder worker stopped unexpectedly.")?
}
