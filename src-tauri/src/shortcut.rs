use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Mutex,
};
use std::time::{Duration, Instant};

use crate::app_settings::load_recording_shortcut;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

#[cfg(target_os = "linux")]
mod wayland;

const DEFAULT_RECORDING_SHORTCUT: &str = "Ctrl+Alt+A";
pub(crate) const SHORTCUT_TEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingShortcutState {
    #[default]
    Unconfigured,
    SetupRequired,
    Registering,
    Active,
    Invalid,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingShortcutBackend {
    #[default]
    Native,
    #[cfg(target_os = "linux")]
    WaylandPortal,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingShortcutSource {
    #[default]
    None,
    Saved,
    Default,
    Custom,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecordingShortcutStatus {
    pub backend: RecordingShortcutBackend,
    pub state: RecordingShortcutState,
    pub source: RecordingShortcutSource,
    pub requested_shortcut: Option<String>,
    pub active_shortcut: Option<String>,
    pub detail: Option<String>,
}

#[derive(Default)]
pub struct ShortcutService {
    status: Mutex<RecordingShortcutStatus>,
    shortcut_test: ShortcutTest,
    key_down: AtomicBool,
    activation_in_progress: AtomicBool,
    capturing_in_main_window: AtomicBool,
    pub(crate) external_recording: Mutex<Option<crate::shortcut_flow::ExternalRecording>>,
    #[cfg(target_os = "linux")]
    wayland_session: tauri::async_runtime::Mutex<Option<wayland::Session>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutTestResult {
    Received,
    TimedOut,
    Cancelled,
}

struct PendingShortcutTest {
    deadline: Instant,
    result: mpsc::SyncSender<ShortcutTestResult>,
}

#[derive(Default)]
struct ShortcutTest {
    pending: Mutex<Option<PendingShortcutTest>>,
}

impl ShortcutTest {
    fn begin(&self, timeout: Duration) -> Result<mpsc::Receiver<ShortcutTestResult>, String> {
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "Shortcut test is unavailable.")?;
        let now = Instant::now();
        if pending.as_ref().is_some_and(|test| test.deadline > now) {
            return Err("A shortcut test is already waiting.".into());
        }
        let (result, receiver) = mpsc::sync_channel(1);
        *pending = Some(PendingShortcutTest {
            result,
            deadline: now + timeout,
        });
        Ok(receiver)
    }

    fn observe_activation(&self, outside_speakex: bool) -> bool {
        let Ok(mut pending) = self.pending.lock() else {
            return false;
        };
        let Some(test) = pending.as_ref() else {
            return false;
        };
        if test.deadline <= Instant::now() {
            pending.take();
            return false;
        }
        if outside_speakex {
            if let Some(test) = pending.take() {
                let _ = test.result.try_send(ShortcutTestResult::Received);
            }
        }
        true
    }

    fn cancel(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(test) = pending.take() {
                let _ = test.result.try_send(ShortcutTestResult::Cancelled);
            }
        }
    }
}

impl ShortcutService {
    pub(crate) fn set_capture_active(&self, active: bool) {
        self.capturing_in_main_window
            .store(active, Ordering::Release);
    }

    pub fn status(&self) -> Result<RecordingShortcutStatus, String> {
        self.status
            .lock()
            .map(|status| status.clone())
            .map_err(|_| "recording shortcut state is unavailable".to_string())
    }

    pub(crate) fn begin_test(&self) -> Result<mpsc::Receiver<ShortcutTestResult>, String> {
        let status = self
            .status
            .lock()
            .map_err(|_| "Recording shortcut state is unavailable.")?;
        if status.state != RecordingShortcutState::Active {
            return Err("Enable a global shortcut before testing it.".into());
        }
        self.shortcut_test.begin(SHORTCUT_TEST_TIMEOUT)
    }

    pub(crate) fn cancel_test(&self) {
        self.shortcut_test.cancel();
    }

    fn replace_status(
        &self,
        next_status: RecordingShortcutStatus,
    ) -> Result<RecordingShortcutStatus, String> {
        let mut status = self
            .status
            .lock()
            .map_err(|_| "recording shortcut state is unavailable".to_string())?;
        if next_status.state != RecordingShortcutState::Active {
            self.shortcut_test.cancel();
        }
        *status = next_status.clone();

        Ok(next_status)
    }
}

pub fn initialize<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let Some(shortcut_service) = app.try_state::<ShortcutService>() else {
        return Err("recording shortcut service is unavailable during startup".to_string());
    };

    #[cfg(target_os = "linux")]
    if uses_wayland_portal() {
        return wayland::initialize(app, shortcut_service.inner());
    }

    match load_saved_recording_shortcut(app) {
        Ok(saved_shortcut) => {
            let request = startup_shortcut_request(saved_shortcut);
            let _ = apply_recording_shortcut_with_source(
                app,
                shortcut_service.inner(),
                request.shortcut,
                request.source,
            )?;
        }
        Err(error) => {
            let _ = shortcut_service.replace_status(unavailable_status(
                RecordingShortcutSource::None,
                None,
                format!("failed to load recording shortcut setting: {error}"),
            ))?;
        }
    }

    Ok(())
}

pub async fn apply_recording_shortcut<R: Runtime>(
    app: &AppHandle<R>,
    shortcut_service: &ShortcutService,
    shortcut: Option<String>,
) -> Result<RecordingShortcutStatus, String> {
    #[cfg(target_os = "linux")]
    if uses_wayland_portal() {
        return wayland::apply(
            app,
            shortcut_service,
            shortcut,
            RecordingShortcutSource::Custom,
        )
        .await;
    }

    apply_recording_shortcut_with_source(
        app,
        shortcut_service,
        shortcut,
        RecordingShortcutSource::Custom,
    )
}

pub(crate) fn uses_wayland_portal() -> bool {
    cfg!(target_os = "linux")
        && match std::env::var("XDG_SESSION_TYPE").as_deref() {
            Ok("wayland") => true,
            Ok("x11") => false,
            _ => std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()),
        }
}

fn apply_recording_shortcut_with_source<R: Runtime>(
    app: &AppHandle<R>,
    shortcut_service: &ShortcutService,
    shortcut: Option<String>,
    source: RecordingShortcutSource,
) -> Result<RecordingShortcutStatus, String> {
    let requested_shortcut = normalize_shortcut_value(shortcut.as_deref());
    let parsed_shortcut = requested_shortcut
        .as_deref()
        .map(parse_shortcut)
        .transpose();

    let current = shortcut_service.status()?;
    let has_active_binding = current.state == RecordingShortcutState::Active;

    match parsed_shortcut {
        Ok(Some(parsed_shortcut)) => {
            let canonical_shortcut = parsed_shortcut.into_string();

            if has_active_binding
                && current.active_shortcut.as_deref() == Some(canonical_shortcut.as_str())
            {
                return shortcut_service.replace_status(active_status(source, canonical_shortcut));
            }

            match register_recording_shortcut(app, canonical_shortcut.as_str()) {
                Ok(()) => {
                    if let Err(error) = unregister_active_shortcut(app, shortcut_service) {
                        let _ = app
                            .global_shortcut()
                            .unregister(canonical_shortcut.as_str());
                        return Err(error);
                    }
                    shortcut_service.key_down.store(false, Ordering::Release);
                    shortcut_service.replace_status(active_status(source, canonical_shortcut))
                }
                Err(_) if has_active_binding => {
                    Err("That shortcut is unavailable. Choose a different combination.".into())
                }
                Err(error) => shortcut_service.replace_status(unavailable_status(
                    source,
                    Some(canonical_shortcut),
                    format!("recording shortcut is unavailable: {error}"),
                )),
            }
        }
        Ok(None) => {
            unregister_active_shortcut(app, shortcut_service)?;
            shortcut_service.key_down.store(false, Ordering::Release);
            shortcut_service.replace_status(RecordingShortcutStatus::default())
        }
        Err(_) if has_active_binding => Err("Choose a valid recording shortcut.".into()),
        Err(error) => shortcut_service.replace_status(invalid_status(
            source,
            requested_shortcut,
            format!("recording shortcut is invalid: {error}"),
        )),
    }
}

fn register_recording_shortcut<R: Runtime>(
    app: &AppHandle<R>,
    shortcut: &str,
) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(shortcut, handle_recording_shortcut_event)
        .map_err(|error| format!("failed to register recording shortcut: {error}"))
}

fn unregister_active_shortcut<R: Runtime>(
    app: &AppHandle<R>,
    shortcut_service: &ShortcutService,
) -> Result<(), String> {
    let active_shortcut = shortcut_service.status()?.active_shortcut;

    if let Some(active_shortcut) = active_shortcut {
        if app
            .global_shortcut()
            .is_registered(active_shortcut.as_str())
        {
            app.global_shortcut()
                .unregister(active_shortcut.as_str())
                .map_err(|error| format!("failed to unregister recording shortcut: {error}"))?;
        }
    }

    Ok(())
}

fn handle_recording_shortcut_event<R: Runtime>(
    app: &AppHandle<R>,
    _shortcut: &Shortcut,
    event: ShortcutEvent,
) {
    handle_activation(app, event.state == ShortcutState::Pressed);
}

fn handle_activation<R: Runtime>(app: &AppHandle<R>, pressed: bool) {
    let Some(service) = app.try_state::<ShortcutService>() else {
        return;
    };
    if !pressed {
        service.key_down.store(false, Ordering::Release);
        return;
    }
    if service.key_down.swap(true, Ordering::AcqRel)
        || service.activation_in_progress.swap(true, Ordering::AcqRel)
    {
        return;
    }

    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<ShortcutService>();
        let inactive = crate::notifications::is_main_window_inactive(&app).unwrap_or(false);
        let capturing = !inactive && service.capturing_in_main_window.load(Ordering::Acquire);
        if !service.shortcut_test.observe_activation(inactive) && !capturing {
            if let Err(error) = crate::shortcut_flow::toggle_recording(&app) {
                eprintln!("failed to toggle recording from the global shortcut: {error}");
            }
        }
        service
            .activation_in_progress
            .store(false, Ordering::Release);
    });
}

fn load_saved_recording_shortcut<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
    load_recording_shortcut(app)
}

fn parse_shortcut(shortcut: &str) -> Result<Shortcut, tauri_plugin_global_shortcut::Error> {
    shortcut.parse().map_err(Into::into)
}

fn normalize_shortcut_value(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn active_status(
    source: RecordingShortcutSource,
    active_shortcut: String,
) -> RecordingShortcutStatus {
    RecordingShortcutStatus {
        backend: RecordingShortcutBackend::Native,
        state: RecordingShortcutState::Active,
        source,
        requested_shortcut: Some(active_shortcut.clone()),
        active_shortcut: Some(active_shortcut),
        detail: None,
    }
}

fn invalid_status(
    source: RecordingShortcutSource,
    requested_shortcut: Option<String>,
    detail: String,
) -> RecordingShortcutStatus {
    RecordingShortcutStatus {
        backend: RecordingShortcutBackend::Native,
        state: RecordingShortcutState::Invalid,
        source,
        requested_shortcut,
        active_shortcut: None,
        detail: Some(detail),
    }
}

fn unavailable_status(
    source: RecordingShortcutSource,
    requested_shortcut: Option<String>,
    detail: String,
) -> RecordingShortcutStatus {
    RecordingShortcutStatus {
        backend: RecordingShortcutBackend::Native,
        state: RecordingShortcutState::Unavailable,
        source,
        requested_shortcut,
        active_shortcut: None,
        detail: Some(detail),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StartupShortcutRequest {
    shortcut: Option<String>,
    source: RecordingShortcutSource,
}

fn startup_shortcut_request(saved_shortcut: Option<String>) -> StartupShortcutRequest {
    match saved_shortcut {
        Some(saved_shortcut) => StartupShortcutRequest {
            shortcut: Some(saved_shortcut),
            source: RecordingShortcutSource::Saved,
        },
        None => StartupShortcutRequest {
            shortcut: Some(DEFAULT_RECORDING_SHORTCUT.to_string()),
            source: RecordingShortcutSource::Default,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_test_consumes_the_keypress_and_requires_focus_outside_speakex() {
        let test = ShortcutTest::default();
        let outcome = test.begin(SHORTCUT_TEST_TIMEOUT).unwrap();

        assert!(test.observe_activation(false));
        assert_eq!(outcome.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(test.observe_activation(true));
        assert_eq!(outcome.try_recv(), Ok(ShortcutTestResult::Received));
        assert!(!test.observe_activation(true));
    }

    #[test]
    fn shortcut_test_can_be_cancelled_or_expire_without_swallowing_the_next_press() {
        let test = ShortcutTest::default();
        let outcome = test.begin(SHORTCUT_TEST_TIMEOUT).unwrap();
        assert!(test.begin(SHORTCUT_TEST_TIMEOUT).is_err());
        test.cancel();
        assert_eq!(outcome.try_recv(), Ok(ShortcutTestResult::Cancelled));
        assert!(!test.observe_activation(true));

        let _outcome = test.begin(Duration::ZERO).unwrap();
        assert!(!test.observe_activation(true));
    }

    #[test]
    fn normalizes_shortcut_values() {
        assert_eq!(normalize_shortcut_value(None), None);
        assert_eq!(normalize_shortcut_value(Some("")), None);
        assert_eq!(normalize_shortcut_value(Some("  ")), None);
        assert_eq!(
            normalize_shortcut_value(Some("  Ctrl+Alt+A  ")),
            Some("Ctrl+Alt+A".to_string())
        );
    }

    #[test]
    fn prefers_saved_shortcut_at_startup() {
        assert_eq!(
            startup_shortcut_request(Some("Ctrl+Shift+R".to_string())),
            StartupShortcutRequest {
                shortcut: Some("Ctrl+Shift+R".to_string()),
                source: RecordingShortcutSource::Saved,
            }
        );
    }

    #[test]
    fn falls_back_to_default_shortcut_at_startup() {
        assert_eq!(
            startup_shortcut_request(None),
            StartupShortcutRequest {
                shortcut: Some(DEFAULT_RECORDING_SHORTCUT.to_string()),
                source: RecordingShortcutSource::Default,
            }
        );
    }

    #[test]
    fn builds_active_shortcut_status() {
        assert_eq!(
            active_status(
                RecordingShortcutSource::Default,
                DEFAULT_RECORDING_SHORTCUT.to_string(),
            ),
            RecordingShortcutStatus {
                backend: RecordingShortcutBackend::Native,
                state: RecordingShortcutState::Active,
                source: RecordingShortcutSource::Default,
                requested_shortcut: Some(DEFAULT_RECORDING_SHORTCUT.to_string()),
                active_shortcut: Some(DEFAULT_RECORDING_SHORTCUT.to_string()),
                detail: None,
            }
        );
    }

    #[test]
    fn builds_invalid_shortcut_status() {
        assert_eq!(
            invalid_status(
                RecordingShortcutSource::Custom,
                Some("???".to_string()),
                "recording shortcut is invalid: bad shortcut".to_string(),
            ),
            RecordingShortcutStatus {
                backend: RecordingShortcutBackend::Native,
                state: RecordingShortcutState::Invalid,
                source: RecordingShortcutSource::Custom,
                requested_shortcut: Some("???".to_string()),
                active_shortcut: None,
                detail: Some("recording shortcut is invalid: bad shortcut".to_string()),
            }
        );
    }

    #[test]
    fn builds_unavailable_shortcut_status() {
        assert_eq!(
            unavailable_status(
                RecordingShortcutSource::Saved,
                Some("Ctrl+Alt+A".to_string()),
                "recording shortcut is unavailable: already in use".to_string(),
            ),
            RecordingShortcutStatus {
                backend: RecordingShortcutBackend::Native,
                state: RecordingShortcutState::Unavailable,
                source: RecordingShortcutSource::Saved,
                requested_shortcut: Some("Ctrl+Alt+A".to_string()),
                active_shortcut: None,
                detail: Some("recording shortcut is unavailable: already in use".to_string()),
            }
        );
    }
}
