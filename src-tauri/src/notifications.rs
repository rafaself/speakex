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

pub(crate) fn notify_shortcut_transcript_copied<R: Runtime>(app: &AppHandle<R>) {
    if show_if_main_window_inactive(
        app,
        "Transcript copied",
        "Paste it into the destination field when you’re ready.",
    )
    .is_err()
    {
        eprintln!("failed to send shortcut clipboard notification");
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
        notification_failure_body, should_show_for_window_visibility, FAILURE_BODY,
        SHORTCUT_FAILURE_BODY,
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
}
