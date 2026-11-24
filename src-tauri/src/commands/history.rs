use crate::history_database::HistoryDatabase;
use crate::history_repository::{
    ClearErrorLogsResult, ClearHistoryResult, DeleteTranscriptionResult, ErrorLogEntry,
    HistoryRepository, HistoryTranscription, HistoryTranscriptionSummary, NewErrorLog,
};
use serde::Deserialize;

#[tauri::command]
pub fn get_history(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Vec<HistoryTranscriptionSummary>, String> {
    HistoryRepository::new(history_database.inner().clone()).get_history()
}

#[tauri::command]
pub fn get_transcription(
    id: String,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Option<HistoryTranscription>, String> {
    validate_history_id(&id)?;
    HistoryRepository::new(history_database.inner().clone()).get_transcription(&id)
}

#[tauri::command]
pub fn delete_transcription(
    id: String,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<DeleteTranscriptionResult, String> {
    validate_history_id(&id)?;
    HistoryRepository::new(history_database.inner().clone()).delete_transcription(&id)
}

#[tauri::command]
pub fn clear_history(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<ClearHistoryResult, String> {
    HistoryRepository::new(history_database.inner().clone()).clear_history()
}

fn validate_history_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
        return Err("Invalid history identifier.".into());
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CreateErrorLogRequest {
    scope: String,
    source: String,
    summary: String,
    detail: String,
}

#[tauri::command]
pub fn get_error_logs(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<Vec<ErrorLogEntry>, String> {
    HistoryRepository::new(history_database.inner().clone()).get_error_logs()
}

#[tauri::command]
pub fn clear_error_logs(
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<ClearErrorLogsResult, String> {
    HistoryRepository::new(history_database.inner().clone()).clear_error_logs()
}

#[tauri::command]
pub fn create_error_log(
    request: CreateErrorLogRequest,
    history_database: tauri::State<'_, HistoryDatabase>,
) -> Result<(), String> {
    request.validate()?;
    HistoryRepository::new(history_database.inner().clone()).save_error_log(&NewErrorLog {
        scope: request.scope,
        source: request.source,
        summary: request.summary,
        detail: request.detail,
    })
}

impl CreateErrorLogRequest {
    fn validate(&self) -> Result<(), String> {
        if self.source != "frontend"
            || !matches!(
                self.scope.as_str(),
                "recording" | "transcription" | "settings" | "history"
            )
            || self.summary.trim().is_empty()
            || self.summary.len() > 256
            || self.detail.trim().is_empty()
            || self.detail.len() > 8_192
        {
            return Err("Invalid error log entry.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_frontend_log_payloads_and_rejects_other_sources() {
        let mut entry = CreateErrorLogRequest {
            source: "frontend".into(),
            scope: "recording".into(),
            summary: "Recording failed".into(),
            detail: "Audio source disconnected".into(),
        };
        assert!(entry.validate().is_ok());
        entry.source = "backend".into();
        assert!(entry.validate().is_err());
        entry.source = "frontend".into();
        entry.detail = "a".repeat(8_193);
        assert!(entry.validate().is_err());
        assert!(validate_history_id(&"a".repeat(129)).is_err());
    }
}
