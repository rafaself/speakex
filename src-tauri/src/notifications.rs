use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

use crate::tray::MAIN_WINDOW_LABEL;

const COMPLETION_TITLE: &str = "Transcription complete";
const COMPLETION_BODY: &str = "Your recording has been transcribed.";
const FAILURE_TITLE: &str = "Transcription failed";
const FAILURE_BODY: &str = "SpeakeX could not transcribe your recording. Open the app for details.";
const SHORTCUT_FAILURE_TITLE: &str = "Shortcut transcription failed";
const SHORTCUT_FAILURE_BODY: &str =
    "SpeakeX could not deliver the shortcut transcript. Open the app for details.";

pub(crate) fn notify_shortcut_recording_started<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_inactive(
        app,
        "Recording started",
        "Press your shortcut again to stop.",
    )
    .is_err()
    {
        eprintln!("failed to send recording start notification");
    }
}

pub(crate) fn notify_shortcut_recording_start_failed<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_inactive(
        app,
        "Could not start recording",
        "Check your microphone in SpeakeX.",
    )
    .is_err()
    {
        eprintln!("failed to send recording start failure notification");
    }
}

pub fn notify_manual_transcription_completed<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_hidden(app, COMPLETION_TITLE, COMPLETION_BODY).is_err() {
        eprintln!("failed to send transcription completion notification");
    }
}

pub fn notify_manual_transcription_failed<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_hidden(app, FAILURE_TITLE, notification_failure_body()).is_err() {
        eprintln!("failed to send transcription failure notification");
    }
}

pub fn notify_shortcut_transcription_failed<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_inactive(app, SHORTCUT_FAILURE_TITLE, SHORTCUT_FAILURE_BODY).is_err() {
        eprintln!("failed to send shortcut transcription failure notification");
    }
}

pub(crate) fn notify_shortcut_transcript_copied<R: Runtime>(
    app: &AppHandle<R>,
    needs_keyboard_access: bool,
) {
    if show_if_main_window_inactive(
        app,
        "Transcript copied",
        shortcut_clipboard_body(needs_keyboard_access),
    )
    .is_err()
    {
        eprintln!("failed to send shortcut clipboard notification");
    }
}

fn shortcut_clipboard_body(needs_keyboard_access: bool) -> &'static str {
    if needs_keyboard_access {
        "Restore keyboard access in SpeakeX Settings → Shortcuts. Paste this transcript with Ctrl+V."
    } else if cfg!(target_os = "macos") {
        "Paste with Command+V."
    } else {
        "Paste with Ctrl+V."
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShortcutHistoryWarning {
    pub(crate) session_id: String,
    pub(crate) title: &'static str,
    pub(crate) body: &'static str,
}

impl ShortcutHistoryWarning {
    pub(crate) fn new(session_id: String, history_saved: bool, copied_to_clipboard: bool) -> Self {
        Self {
            session_id,
            title: if history_saved {
                "Could not update the History entry"
            } else {
                "Could not save transcript to History"
            },
            body: if copied_to_clipboard {
                "Your transcript is on the clipboard. Open Recorder and choose Retry local save."
            } else {
                "SpeakeX could not copy the transcript. Open Recorder and choose Retry local save."
            },
        }
    }
}

pub(crate) fn notify_shortcut_history_warning<R: Runtime>(
    app: &AppHandle<R>,
    warning: &ShortcutHistoryWarning,
) {
    if show_if_main_window_inactive(app, warning.title, warning.body).is_err() {
        eprintln!("failed to send shortcut history warning");
    }
}

pub fn notify_remote_cleanup_warning<R: Runtime>(app: &AppHandle<R>, shortcut: bool) {
    let title = "Remote audio cleanup failed";
    let body = "The transcription provider may still have the uploaded recording.";
    let result = if shortcut {
        show_if_main_window_inactive(app, title, body)
    } else {
        show_if_main_window_hidden(app, title, body)
    };
    if result.is_err() {
        eprintln!("failed to send remote audio cleanup notification");
    }
}

fn show_if_main_window_hidden<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: impl Into<String>,
) -> Result<(), String> {
    if !should_show_for_hidden_main_window(app)? {
        return Ok(());
    }

    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|error| format!("notification delivery failed: {error}"))
}

fn should_show_for_hidden_main_window<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return Ok(false);
    };

    window
        .is_visible()
        .map(should_show_for_window_visibility)
        .map_err(|error| format!("failed to read main window visibility: {error}"))
}

fn show_if_main_window_inactive<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: impl Into<String>,
) -> Result<(), String> {
    if !is_main_window_inactive(app)? {
        return Ok(());
    }

    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|error| format!("notification delivery failed: {error}"))
}

pub(crate) fn is_main_window_inactive<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return Ok(true);
    };

    let is_visible = window
        .is_visible()
        .map_err(|error| format!("failed to read main window visibility: {error}"))?;

    if !is_visible {
        return Ok(true);
    }

    window
        .is_focused()
        .map(|is_focused| !is_focused)
        .map_err(|error| format!("failed to read main window focus: {error}"))
}

fn should_show_for_window_visibility(is_visible: bool) -> bool {
    !is_visible
}

fn notification_failure_body() -> String {
    FAILURE_BODY.to_string()
}

#[cfg(test)]
mod tests {
    use super::{
        notification_failure_body, shortcut_clipboard_body, should_show_for_window_visibility,
        ShortcutHistoryWarning, FAILURE_BODY, SHORTCUT_FAILURE_BODY,
    };

    #[test]
    fn only_shows_notifications_when_main_window_is_hidden() {
        assert!(should_show_for_window_visibility(false));
        assert!(!should_show_for_window_visibility(true));
    }

    #[test]
    fn failure_notifications_use_generic_privacy_safe_body() {
        assert_eq!(notification_failure_body(), FAILURE_BODY.to_string());
    }

    #[test]
    fn shortcut_failure_notifications_use_generic_body() {
        assert_eq!(
            SHORTCUT_FAILURE_BODY,
            "SpeakeX could not deliver the shortcut transcript. Open the app for details."
        );
    }

    #[test]
    fn shortcut_clipboard_message_distinguishes_missing_access_from_manual_paste() {
        assert!(shortcut_clipboard_body(true).starts_with("Restore keyboard access"));
        let paste = if cfg!(target_os = "macos") {
            "Paste with Command+V."
        } else {
            "Paste with Ctrl+V."
        };
        assert_eq!(shortcut_clipboard_body(false), paste);
    }

    #[test]
    fn shortcut_history_warning_distinguishes_save_and_update_failures() {
        let save_failure = ShortcutHistoryWarning::new("recording-1".into(), false, true);
        assert_eq!(save_failure.title, "Could not save transcript to History");
        assert!(save_failure.body.contains("is on the clipboard"));
        assert!(save_failure.body.contains("Retry local save"));

        let update_failure = ShortcutHistoryWarning::new("recording-1".into(), true, false);
        assert_eq!(update_failure.title, "Could not update the History entry");
        assert!(update_failure.body.contains("could not copy"));
    }
}
