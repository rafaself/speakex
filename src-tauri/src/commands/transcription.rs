use crate::app_settings::load_transcription_settings;
use crate::notifications;
use crate::recorder::RecorderService;
use crate::recording_transcription::{
    completed_status, write_transcript_to_clipboard, CompletedTranscriptionStatus,
    RecordingSubmission, RecordingTranscription, RecordingTranscriptionSettings,
    RunCompletedRecordingTranscriptionResult,
};
use crate::tray::MAIN_WINDOW_LABEL;
use serde::Deserialize;
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub fn copy_transcript(app: AppHandle, window: WebviewWindow, text: String) -> Result<(), String> {
    const MAX_CLIPBOARD_TEXT_BYTES: usize = 1024 * 1024;
    if window.label() != MAIN_WINDOW_LABEL {
        return Err("Copying a transcript is only available in the main window.".into());
    }
    if text.len() > MAX_CLIPBOARD_TEXT_BYTES || text.trim().is_empty() {
        return Err("The transcript is empty or too large to copy.".into());
    }
    write_transcript_to_clipboard(&app, text)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RunCompletedRecordingTranscriptionRequest {
    session_id: String,
    submission: RecordingSubmission,
}

#[tauri::command]
pub async fn run_completed_recording_transcription(
    app: AppHandle,
    request: RunCompletedRecordingTranscriptionRequest,
    recorder_service: State<'_, RecorderService>,
    workflow: State<'_, RecordingTranscription>,
) -> Result<RunCompletedRecordingTranscriptionResult, String> {
    let recording = recorder_service.completed_recording(&request.session_id)?;
    let settings = if matches!(request.submission, RecordingSubmission::RetryLocal) {
        RecordingTranscriptionSettings::default()
    } else {
        load_transcription_settings(&app)?.into()
    };
    let workflow = workflow.inner().clone();

    let outcome = tauri::async_runtime::spawn(async move {
        workflow
            .run_recording(recording, settings, request.submission)
            .await
    })
    .await
    .map_err(|_| "Transcription task stopped unexpectedly.")?;

    match outcome {
        Ok(result) => {
            if result.remote_cleanup_error.is_some() {
                notifications::notify_remote_cleanup_warning(&app, false);
            } else {
                notifications::notify_manual_transcription_completed(&app);
            }
            Ok(result)
        }
        Err(error) => {
            notifications::notify_manual_transcription_failed(&app);
            Err(error)
        }
    }
}

#[tauri::command]
pub fn get_completed_transcription_status(
    session_id: String,
    recorder_service: State<'_, RecorderService>,
) -> Result<Option<CompletedTranscriptionStatus>, String> {
    let Ok(completed) = recorder_service.completed_recording(&session_id) else {
        return Ok(None);
    };
    completed_status(&completed).map(Some)
}

#[cfg(test)]
mod tests {
    use super::RunCompletedRecordingTranscriptionRequest;
    use serde_json::{from_value, json};

    #[test]
    fn transcription_ipc_accepts_session_and_selection_but_rejects_audio_paths() {
        assert!(
            from_value::<RunCompletedRecordingTranscriptionRequest>(json!({
                "sessionId": "recording-1",
                "submission": {"kind": "transcribe", "expectedProvider": "openai"}
            }))
            .is_ok()
        );
        assert!(
            from_value::<RunCompletedRecordingTranscriptionRequest>(json!({
                "sessionId": "recording-1",
                "submission": {"kind": "retryLocal"},
                "audioInput": { "path": "arbitrary.txt", "mimeType": "audio/wav" }
            }))
            .is_err()
        );
    }
}
