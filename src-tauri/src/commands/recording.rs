use crate::recorder::{
    ActiveRecordingSession, CancelledRecording, RecorderError, RecorderService, RecorderSnapshot,
    RecordingInputDevice, StoppedRecording,
};
use crate::tray;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn list_recording_input_devices(
    app: AppHandle,
) -> Result<Vec<RecordingInputDevice>, String> {
    recorder_task(app, |service| {
        service
            .list_input_devices()
            .map_err(|error| format!("failed to list recording input devices: {error}"))
    })
    .await
}

#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    device_name: Option<String>,
) -> Result<ActiveRecordingSession, String> {
    recording_transition(app, "start", move |service| service.start(device_name)).await
}

#[tauri::command]
pub async fn get_recording_status(app: AppHandle) -> Result<RecorderSnapshot, String> {
    let tray_app = app.clone();
    recorder_task(app, move |service| {
        let result = service
            .snapshot()
            .map_err(|error| format!("failed to read recording status: {error}"));
        if let Ok(snapshot) = &result {
            let _ = tray::sync_recording_menu_for_snapshot(&tray_app, snapshot);
        } else {
            let _ = tray::sync_recording_menu(&tray_app);
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<StoppedRecording, String> {
    recording_transition(app, "stop", RecorderService::stop).await
}

#[tauri::command]
pub async fn cancel_recording(app: AppHandle) -> Result<CancelledRecording, String> {
    recording_transition(app, "cancel", RecorderService::cancel).await
}

#[tauri::command]
pub async fn discard_completed_recording(
    app: AppHandle,
    session_id: String,
) -> Result<CancelledRecording, String> {
    let tray_app = app.clone();
    recorder_task(app, move |service| {
        let result = service.discard_completed(&session_id);
        let _ = tray::sync_recording_menu(&tray_app);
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
        let _ = tray::sync_recording_menu(&tray_app);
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
