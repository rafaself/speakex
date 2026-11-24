use crate::app_settings::load_transcription_settings;
use crate::history_database::HistoryDatabase;
use crate::history_repository::HistoryRepository;
use crate::manual_flow::{
    ManualTranscriptionFlow, ManualTranscriptionSettings, RunCompletedRecordingTranscriptionResult,
};
use crate::notifications;
use crate::recorder::RecorderService;
use crate::transcription::TranscriptionService;
use serde::Deserialize;
use tauri::{AppHandle, State};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RunCompletedRecordingTranscriptionRequest {
    session_id: String,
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
    let settings = load_transcription_settings(&app)?;
    let manual_flow = ManualTranscriptionFlow::new(
        transcription_service.inner().clone(),
        HistoryRepository::new(history_database.inner().clone()),
        app.clone(),
    );

    let outcome = tauri::async_runtime::spawn(async move {
        manual_flow
            .run_recording(
                recording,
                ManualTranscriptionSettings {
                    default_language: settings.default_language,
                    auto_copy: settings.auto_copy,
                    save_audio_files: settings.save_audio_files,
                    save_transcription_history: settings.save_transcription_history,
                    paste_after_transcription: false,
                },
            )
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
pub fn has_completed_recording_audio(
    request: RunCompletedRecordingTranscriptionRequest,
    recorder_service: State<'_, RecorderService>,
) -> bool {
    recorder_service
        .completed_recording(&request.session_id)
        .is_ok_and(|completed| {
            completed
                .transcription
                .try_lock()
                .is_ok_and(|state| state.can_retry_local_steps())
                || crate::recording_files::open_recording(&completed.recording.audio_input.path)
                    .is_ok()
        })
}

#[cfg(test)]
mod tests {
    use super::RunCompletedRecordingTranscriptionRequest;
    use serde_json::{from_value, json};

    #[test]
    fn transcription_ipc_accepts_only_a_session_id() {
        assert!(
            from_value::<RunCompletedRecordingTranscriptionRequest>(json!({
                "sessionId": "recording-1"
            }))
            .is_ok()
        );
        assert!(
            from_value::<RunCompletedRecordingTranscriptionRequest>(json!({
                "sessionId": "recording-1",
                "audioInput": { "path": "arbitrary.txt", "mimeType": "audio/wav" }
            }))
            .is_err()
        );
    }
}
