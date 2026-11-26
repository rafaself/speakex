use crate::app_settings::load_transcription_settings;
use crate::history_database::HistoryDatabase;
use crate::history_repository::HistoryRepository;
use crate::manual_flow::{
    write_transcript_to_clipboard, ManualTranscriptionFlow, ManualTranscriptionSettings,
    RecordingSubmission, RunCompletedRecordingTranscriptionResult,
};
use crate::notifications;
use crate::recorder::RecorderService;
use crate::transcription::{ProviderId, TranscriptionService};
use crate::tray::MAIN_WINDOW_LABEL;
use serde::{Deserialize, Serialize};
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
    history_database: tauri::State<'_, HistoryDatabase>,
    transcription_service: State<'_, TranscriptionService>,
) -> Result<RunCompletedRecordingTranscriptionResult, String> {
    let recording = recorder_service.completed_recording(&request.session_id)?;
    let settings = if matches!(request.submission, RecordingSubmission::RetryLocal) {
        ManualTranscriptionSettings::default()
    } else {
        let settings = load_transcription_settings(&app)?;
        ManualTranscriptionSettings {
            provider: settings.provider,
            model: settings.model,
            default_language: settings.default_language,
            auto_copy: settings.auto_copy,
            save_audio_files: settings.save_audio_files,
            save_transcription_history: settings.save_transcription_history,
            paste_after_transcription: false,
        }
    };
    let manual_flow = ManualTranscriptionFlow::new(
        transcription_service.inner().clone(),
        HistoryRepository::new(history_database.inner().clone()),
        app.clone(),
    );

    let outcome = tauri::async_runtime::spawn(async move {
        manual_flow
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompletedTranscriptionStatus {
    attempted_provider: Option<ProviderId>,
    has_audio: bool,
    has_result: bool,
    can_retry_local_steps: bool,
}

#[tauri::command]
pub fn get_completed_transcription_status(
    session_id: String,
    recorder_service: State<'_, RecorderService>,
) -> Result<Option<CompletedTranscriptionStatus>, String> {
    let Ok(completed) = recorder_service.completed_recording(&session_id) else {
        return Ok(None);
    };
    let state = completed
        .transcription
        .try_lock()
        .map_err(|_| "Transcription is already running for this recording.")?;
    let path = state.audio_path(&completed.recording.audio_input.path);
    Ok(Some(CompletedTranscriptionStatus {
        attempted_provider: state.attempted_provider(),
        has_audio: crate::recording_files::open_recording(path).is_ok(),
        has_result: state.has_result(),
        can_retry_local_steps: state.can_retry_local_steps(),
    }))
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
