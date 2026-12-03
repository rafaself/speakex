use super::{
    handle_activation, normalize_shortcut_value, parse_shortcut, startup_shortcut_request,
    RecordingShortcutBackend, RecordingShortcutSource, RecordingShortcutState,
    RecordingShortcutStatus, ShortcutService,
};
use crate::app_settings::{
    load_recording_shortcut, set_wayland_shortcut_enabled, wayland_shortcut_enabled,
};
use crate::linux_portal::{
    close_object, connect, create_session, desktop_proxy, handle_token, request, PortalError,
    Response, DESKTOP, SESSION,
};
use std::{collections::HashMap, future::poll_fn, pin::Pin, sync::atomic::Ordering, task::Poll};
use tauri::{async_runtime, AppHandle, Emitter, Manager, Runtime};
use zbus::{
    export::futures_core::Stream,
    zvariant::{OwnedObjectPath, Value},
    Connection, Proxy,
};

const GLOBAL: &str = "org.freedesktop.portal.GlobalShortcuts";
const SHORTCUT_ID: &str = "toggle-recording";
const STATUS_EVENT: &str = "recording-shortcut-changed";

type ShortcutDescription = (String, Response);

pub(super) struct Session {
    connection: Connection,
    path: OwnedObjectPath,
    listener: async_runtime::JoinHandle<()>,
}

impl Session {
    async fn close(self) {
        self.listener.abort();
        close_object(&self.connection, self.path.as_str(), SESSION).await;
    }
}

pub(super) fn initialize<R: Runtime>(
    app: &AppHandle<R>,
    service: &ShortcutService,
) -> Result<(), String> {
    let (request, opted_in) = match load_recording_shortcut(app).and_then(|shortcut| {
        wayland_shortcut_enabled(app).map(|enabled| (startup_shortcut_request(shortcut), enabled))
    }) {
        Ok(preferences) => preferences,
        Err(error) => {
            service.replace_status(status(
                RecordingShortcutState::Unavailable,
                RecordingShortcutSource::None,
                None,
                None,
                Some(error),
            ))?;
            return Ok(());
        }
    };
    service.replace_status(status(
        if opted_in {
            RecordingShortcutState::Registering
        } else {
            RecordingShortcutState::SetupRequired
        },
        request.source,
        request.shortcut.clone(),
        None,
        None,
    ))?;
    if opted_in {
        let app = app.clone();
        async_runtime::spawn(async move {
            let service = app.state::<ShortcutService>();
            if let Err(error) = apply(&app, service.inner(), request.shortcut, request.source).await
            {
                eprintln!("failed to restore the Wayland recording shortcut: {error}");
            }
        });
    }
    Ok(())
}

pub(super) async fn apply<R: Runtime>(
    app: &AppHandle<R>,
    service: &ShortcutService,
    requested: Option<String>,
    source: RecordingShortcutSource,
) -> Result<RecordingShortcutStatus, String> {
    let mut session = service
        .wayland_session
        .try_lock()
        .map_err(|_| "Finish the desktop shortcut setup first.")?;
    let requested = normalize_shortcut_value(requested.as_deref());
    let current = service.status()?;
    if session.is_some()
        && current.state == RecordingShortcutState::Active
        && requested == current.requested_shortcut
    {
        return Ok(current);
    }

    if source == RecordingShortcutSource::Custom {
        set_wayland_shortcut_enabled(app, false)?;
    }
    service.cancel_test();
    service.key_down.store(false, Ordering::Release);
    if let Some(previous) = session.take() {
        previous.close().await;
    }

    let Some(preference) = requested.as_deref() else {
        return publish(
            app,
            service,
            status(
                RecordingShortcutState::SetupRequired,
                source,
                None,
                None,
                None,
            ),
        );
    };
    let Ok(parsed) = parse_shortcut(preference) else {
        return publish(
            app,
            service,
            status(
                RecordingShortcutState::Invalid,
                source,
                requested,
                None,
                Some("Choose a valid recording shortcut.".into()),
            ),
        );
    };

    publish(
        app,
        service,
        status(
            RecordingShortcutState::Registering,
            source,
            requested.clone(),
            None,
            None,
        ),
    )?;
    match register(app, parsed.into_string(), source, requested.clone()).await {
        Ok((registered, actual)) => {
            if let Err(error) = set_wayland_shortcut_enabled(app, true) {
                let updated = publish(
                    app,
                    service,
                    status(
                        RecordingShortcutState::Active,
                        source,
                        requested,
                        Some(actual),
                        Some(error),
                    ),
                )?;
                *session = Some(registered);
                return Ok(updated);
            }
            *session = Some(registered);
            publish(
                app,
                service,
                status(
                    RecordingShortcutState::Active,
                    source,
                    requested,
                    Some(actual),
                    None,
                ),
            )
        }
        Err(error) => {
            let (state, detail) = match error {
                PortalError::Cancelled => (
                    RecordingShortcutState::SetupRequired,
                    "Desktop shortcut setup was cancelled. Enable it to try again.".into(),
                ),
                PortalError::Unavailable(detail) => (RecordingShortcutState::Unavailable, detail),
                PortalError::Bus(error) => {
                    eprintln!("Wayland shortcut portal request failed: {error}");
                    (
                        RecordingShortcutState::Unavailable,
                        "The desktop could not enable global shortcuts. Try again or use the Recorder or tray.".into(),
                    )
                }
            };
            publish(
                app,
                service,
                status(state, source, requested, None, Some(detail)),
            )
        }
    }
}

fn publish<R: Runtime>(
    app: &AppHandle<R>,
    service: &ShortcutService,
    value: RecordingShortcutStatus,
) -> Result<RecordingShortcutStatus, String> {
    let current = service.replace_status(value)?;
    let _ = app.emit(STATUS_EVENT, &current);
    Ok(current)
}

fn status(
    state: RecordingShortcutState,
    source: RecordingShortcutSource,
    requested_shortcut: Option<String>,
    active_shortcut: Option<String>,
    detail: Option<String>,
) -> RecordingShortcutStatus {
    RecordingShortcutStatus {
        backend: RecordingShortcutBackend::WaylandPortal,
        state,
        source,
        requested_shortcut,
        active_shortcut,
        detail,
    }
}

async fn register<R: Runtime>(
    app: &AppHandle<R>,
    canonical: String,
    source: RecordingShortcutSource,
    requested: Option<String>,
) -> Result<(Session, String), PortalError> {
    let connection = connect(app).await?;
    let global = desktop_proxy(&connection, GLOBAL).await?;
    let _version: u32 = global.get_property("version").await?;
    let mut signals = global.receive_all_signals().await?;
    let bus = Proxy::new(
        &connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await?;
    let mut owner = bus
        .receive_signal_with_args("NameOwnerChanged", &[(0, DESKTOP)])
        .await?;

    let session_path = create_session(&connection, &global).await?;
    let native_session = Proxy::new(&connection, DESKTOP, session_path.as_str(), SESSION).await?;

    let binding = async {
        let closed = native_session.receive_signal("Closed").await?;
        let token = handle_token();
        let options = HashMap::from([("handle_token", Value::from(token.as_str()))]);
        let mut description = HashMap::from([(
            "description",
            Value::from("Start or stop SpeakeX recording"),
        )]);
        let trigger = preferred_trigger(&canonical);
        if let Some(trigger) = trigger.as_deref() {
            description.insert("preferred_trigger", Value::from(trigger));
        }
        let shortcuts = [(SHORTCUT_ID, description)];
        let mut response = request(
            &connection,
            &global,
            "BindShortcuts",
            &token,
            &(&session_path, &shortcuts[..], "", options),
        )
        .await?;
        let actual = response
            .remove("shortcuts")
            .and_then(|value| Vec::<ShortcutDescription>::try_from(value).ok())
            .and_then(assigned_trigger)
            .ok_or_else(|| {
                PortalError::Unavailable(
                    "The desktop did not assign a recording shortcut. Try a different combination."
                        .into(),
                )
            })?;
        Ok::<_, PortalError>((closed, actual))
    }
    .await;

    let (mut closed, actual) = match binding {
        Ok(binding) => binding,
        Err(error) => {
            close_object(&connection, session_path.as_str(), SESSION).await;
            return Err(error);
        }
    };

    let app = app.clone();
    let path = session_path.clone();
    let listener = async_runtime::spawn(async move {
        loop {
            let message = poll_fn(|cx| {
                if Pin::new(&mut closed).poll_next(cx).is_ready()
                    || Pin::new(&mut owner).poll_next(cx).is_ready()
                {
                    return Poll::Ready(None);
                }
                Pin::new(&mut signals).poll_next(cx)
            })
            .await;
            let service = app.state::<ShortcutService>();
            let mut session = service.wayland_session.lock().await;
            if !session.as_ref().is_some_and(|current| current.path == path) {
                return;
            }
            let Some(message) = message else {
                session.take();
                service.key_down.store(false, Ordering::Release);
                let _ = publish(
                    &app,
                    service.inner(),
                    status(
                        RecordingShortcutState::Unavailable,
                        source,
                        requested,
                        None,
                        Some(
                            "The desktop shortcut session ended. Enable it again in Settings."
                                .into(),
                        ),
                    ),
                );
                return;
            };
            match message.header().member().map(|member| member.as_str()) {
                Some("Activated" | "Deactivated") => {
                    let Ok((session_path, id, _, _)) =
                        message
                            .body()
                            .deserialize::<(OwnedObjectPath, String, u64, Response)>()
                    else {
                        continue;
                    };
                    if session_path == path
                        && id == SHORTCUT_ID
                        && service
                            .status()
                            .is_ok_and(|status| status.state == RecordingShortcutState::Active)
                    {
                        let pressed = message
                            .header()
                            .member()
                            .is_some_and(|member| member.as_str() == "Activated");
                        handle_activation(&app, pressed);
                    }
                }
                Some("ShortcutsChanged") => {
                    let Ok((session_path, shortcuts)) = message
                        .body()
                        .deserialize::<(OwnedObjectPath, Vec<ShortcutDescription>)>()
                    else {
                        continue;
                    };
                    if session_path != path {
                        continue;
                    }
                    let trigger = assigned_trigger(shortcuts);
                    service.key_down.store(false, Ordering::Release);
                    let (state, detail) = if trigger.is_some() {
                        (RecordingShortcutState::Active, None)
                    } else {
                        (RecordingShortcutState::Unavailable, Some("Assign a shortcut in your desktop’s keyboard settings or enable it again.".into()))
                    };
                    let _ = publish(
                        &app,
                        service.inner(),
                        status(state, source, requested.clone(), trigger, detail),
                    );
                }
                _ => {}
            }
        }
    });

    Ok((
        Session {
            connection,
            path: session_path,
            listener,
        },
        actual,
    ))
}

fn assigned_trigger(shortcuts: Vec<ShortcutDescription>) -> Option<String> {
    shortcuts
        .into_iter()
        .find(|(id, _)| id == SHORTCUT_ID)
        .and_then(|(_, mut values)| values.remove("trigger_description"))
        .and_then(|value| String::try_from(value).ok())
        .filter(|value| {
            !value.trim().is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
        })
}

fn preferred_trigger(canonical: &str) -> Option<String> {
    let mut tokens = canonical.split('+').peekable();
    let mut xdg = Vec::new();
    while let Some(token) = tokens.next() {
        let value = if tokens.peek().is_some() {
            match token {
                "control" => "CTRL",
                "alt" => "ALT",
                "shift" => "SHIFT",
                "super" => "LOGO",
                _ => return None,
            }
            .into()
        } else if let Some(letter) = token.strip_prefix("Key").filter(|key| key.len() == 1) {
            letter.to_ascii_lowercase()
        } else if let Some(digit) = token.strip_prefix("Digit").filter(|key| key.len() == 1) {
            digit.into()
        } else {
            match token {
                "Space" => "space",
                "ArrowUp" => "Up",
                "ArrowDown" => "Down",
                "ArrowLeft" => "Left",
                "ArrowRight" => "Right",
                "Enter" => "Return",
                "Backspace" => "BackSpace",
                "PageUp" => "Page_Up",
                "PageDown" => "Page_Down",
                "Minus" => "minus",
                "Equal" => "equal",
                "Backquote" => "grave",
                "BracketLeft" => "bracketleft",
                "BracketRight" => "bracketright",
                "Slash" => "slash",
                "Backslash" => "backslash",
                "Comma" => "comma",
                "Period" => "period",
                "Semicolon" => "semicolon",
                "Quote" => "apostrophe",
                "Delete" | "Insert" | "Home" | "End" | "Escape" | "Tab" => token,
                _ if token
                    .strip_prefix('F')
                    .and_then(|number| number.parse::<u8>().ok())
                    .is_some() =>
                {
                    token
                }
                _ => return None,
            }
            .into()
        };
        xdg.push(value);
    }
    Some(xdg.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_native_shortcut_preferences_to_xdg_keysyms() {
        assert_eq!(
            preferred_trigger(&parse_shortcut("Ctrl+Alt+S").unwrap().into_string()).as_deref(),
            Some("CTRL+ALT+s")
        );
        assert_eq!(
            preferred_trigger(
                &parse_shortcut("Super+Shift+ArrowLeft")
                    .unwrap()
                    .into_string()
            )
            .as_deref(),
            Some("SHIFT+LOGO+Left")
        );
    }

    #[test]
    fn only_reports_the_trigger_the_portal_actually_assigned() {
        let descriptions = vec![(
            "other".into(),
            HashMap::from([(
                "trigger_description".into(),
                Value::from("Ctrl+B").try_into().unwrap(),
            )]),
        )];
        assert_eq!(assigned_trigger(descriptions), None);
        let descriptions = vec![(
            SHORTCUT_ID.into(),
            HashMap::from([(
                "trigger_description".into(),
                Value::from("Ctrl+Alt+P").try_into().unwrap(),
            )]),
        )];
        assert_eq!(
            assigned_trigger(descriptions).as_deref(),
            Some("Ctrl+Alt+P")
        );
    }
}
