use super::{
    handle_activation, normalize_shortcut_value, parse_shortcut, startup_shortcut_request,
    RecordingShortcutBackend, RecordingShortcutSource, RecordingShortcutState,
    RecordingShortcutStatus, ShortcutService,
};
use crate::app_settings::{
    load_recording_shortcut, set_wayland_shortcut_enabled, wayland_shortcut_enabled,
};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    future::poll_fn,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    task::Poll,
    time::Duration,
};
use tauri::{async_runtime, AppHandle, Emitter, Manager, Runtime};
use zbus::{
    export::futures_core::Stream,
    proxy::{CacheProperties, SignalStream},
    zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value},
    Connection, Proxy,
};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
const GLOBAL: &str = "org.freedesktop.portal.GlobalShortcuts";
const SESSION: &str = "org.freedesktop.portal.Session";
const REQUEST: &str = "org.freedesktop.portal.Request";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const SHORTCUT_ID: &str = "toggle-recording";
const STATUS_EVENT: &str = "recording-shortcut-changed";
const DESKTOP_ENTRY_PREFIX: &str = "[Desktop Entry]\nType=Application\nName=";
const MANAGED_ENTRY_BRAND: &str = "SpeakeX\nX-SpeakeX-Managed=true\n";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

type Response = HashMap<String, OwnedValue>;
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
                RegistrationError::Cancelled => (
                    RecordingShortcutState::SetupRequired,
                    "Desktop shortcut setup was cancelled. Enable it to try again.".into(),
                ),
                RegistrationError::Unavailable(detail) => {
                    (RecordingShortcutState::Unavailable, detail)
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

#[derive(Debug)]
enum RegistrationError {
    Cancelled,
    Unavailable(String),
}

impl From<zbus::Error> for RegistrationError {
    fn from(error: zbus::Error) -> Self {
        eprintln!("Wayland shortcut portal request failed: {error}");
        Self::Unavailable(
            "The desktop could not enable global shortcuts. Try again or use the Recorder or tray."
                .into(),
        )
    }
}

async fn register<R: Runtime>(
    app: &AppHandle<R>,
    canonical: String,
    source: RecordingShortcutSource,
    requested: Option<String>,
) -> Result<(Session, String), RegistrationError> {
    let connection = zbus::connection::Builder::session()?
        .method_timeout(Duration::from_secs(10))
        .build()
        .await?;
    register_app_identity(app, &connection).await?;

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

    let token = handle_token();
    let session_token = format!("{token}_session");
    let options = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("session_handle_token", Value::from(session_token.as_str())),
    ]);
    let mut response = request(&connection, &global, "CreateSession", &token, &(options,)).await?;
    let session_path = response
        .remove("session_handle")
        .and_then(|value| String::try_from(value).ok())
        .and_then(|path| OwnedObjectPath::try_from(path).ok())
        .ok_or_else(|| {
            RegistrationError::Unavailable("The desktop did not create a shortcut session.".into())
        })?;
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
                RegistrationError::Unavailable(
                    "The desktop did not assign a recording shortcut. Try a different combination."
                        .into(),
                )
            })?;
        Ok::<_, RegistrationError>((closed, actual))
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

async fn desktop_proxy(
    connection: &Connection,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    zbus::proxy::Builder::new(connection)
        .destination(DESKTOP)?
        .path(DESKTOP_PATH)?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

fn handle_token() -> String {
    format!("speakex_{}", NEXT_HANDLE.fetch_add(1, Ordering::Relaxed))
}

fn request_path(sender: &str, token: &str) -> String {
    format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        sender.trim_start_matches(':').replace('.', "_")
    )
}

async fn request(
    connection: &Connection,
    proxy: &Proxy<'_>,
    method: &str,
    token: &str,
    arguments: &(impl serde::Serialize + DynamicType + Sync),
) -> Result<Response, RegistrationError> {
    let sender = connection.unique_name().ok_or_else(|| {
        RegistrationError::Unavailable("The desktop session bus is unavailable.".into())
    })?;
    let path = request_path(sender.as_str(), token);
    let request_proxy = Proxy::new(connection, DESKTOP, path.as_str(), REQUEST).await?;
    let mut responses = request_proxy.receive_signal("Response").await?;
    let returned_path: OwnedObjectPath = proxy.call(method, arguments).await?;
    if returned_path.as_str() != path {
        close_object(connection, returned_path.as_str(), REQUEST).await;
        return Err(RegistrationError::Unavailable(
            "The desktop returned an unexpected shortcut request.".into(),
        ));
    }

    let Some(message) = first_response(&mut responses).await else {
        close_object(connection, path.as_str(), REQUEST).await;
        return Err(RegistrationError::Unavailable(
            "Desktop shortcut setup timed out. Enable it to try again.".into(),
        ));
    };
    let (code, results) = message.body().deserialize::<(u32, Response)>()?;
    match code {
        0 => Ok(results),
        1 => Err(RegistrationError::Cancelled),
        _ => Err(RegistrationError::Unavailable(
            "The desktop declined the global shortcut. Try again or use the Recorder or tray."
                .into(),
        )),
    }
}

async fn first_response(responses: &mut SignalStream<'_>) -> Option<zbus::Message> {
    let (stop_timer, timer) = mpsc::channel::<()>();
    let (elapsed, mut expiration) = async_runtime::channel(1);
    async_runtime::spawn_blocking(move || {
        if timer.recv_timeout(REQUEST_TIMEOUT) == Err(mpsc::RecvTimeoutError::Timeout) {
            let _ = elapsed.blocking_send(());
        }
    });
    let response = poll_fn(|cx| {
        if expiration.poll_recv(cx).is_ready() {
            return Poll::Ready(None);
        }
        Pin::new(&mut *responses).poll_next(cx)
    })
    .await;
    drop(stop_timer);
    response
}

async fn close_object(connection: &Connection, path: &str, interface: &str) {
    let _ = connection
        .call_method(Some(DESKTOP), path, Some(interface), "Close", &())
        .await;
}

async fn register_app_identity<R: Runtime>(
    app: &AppHandle<R>,
    connection: &Connection,
) -> Result<(), RegistrationError> {
    let registry = desktop_proxy(connection, REGISTRY).await?;
    let _: u32 = match registry.get_property("version").await {
        Ok(version) => version,
        Err(zbus::Error::MethodError(name, _, _))
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.UnknownInterface"
                    | "org.freedesktop.DBus.Error.UnknownProperty"
            ) =>
        {
            return Ok(())
        }
        Err(error) => return Err(error.into()),
    };
    let app_id = &app.config().identifier;
    ensure_desktop_entry(app, app_id).map_err(|error| {
        eprintln!("failed to register SpeakeX desktop entry: {error}");
        RegistrationError::Unavailable("SpeakeX could not register its desktop launcher. Check your local applications directory and try again.".into())
    })?;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    registry
        .call::<_, _, ()>("Register", &(app_id.as_str(), options))
        .await?;
    Ok(())
}

fn ensure_desktop_entry<R: Runtime>(app: &AppHandle<R>, app_id: &str) -> io::Result<()> {
    if !app_id.contains('.')
        || !app_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid desktop application ID",
        ));
    }
    let data_dir = app.path().data_dir().map_err(io::Error::other)?;
    let filename = format!("{app_id}.desktop");
    let applications = data_dir.join("applications");
    let local_path = applications.join(&filename);
    let data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    if std::env::split_paths(&data_dirs)
        .any(|dir| dir.join("applications").join(&filename).is_file())
    {
        return Ok(());
    }
    let executable = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .map(Ok)
        .unwrap_or_else(std::env::current_exe)?;
    let exec = desktop_exec(&executable)?;
    let entry = format!(
        "{DESKTOP_ENTRY_PREFIX}{MANAGED_ENTRY_BRAND}Exec={exec}\nNoDisplay=true\nTerminal=false\n"
    );
    write_desktop_entry(&local_path, &entry)
}

fn write_desktop_entry(path: &Path, entry: &str) -> io::Result<()> {
    let applications = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(applications)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.file_type().is_file() => return Ok(()),
        Ok(_) => {
            let mut previous = String::new();
            let previous_file = fs::File::open(path)?;
            if previous_file
                .take(16 * 1024)
                .read_to_string(&mut previous)
                .is_err()
                // Allow the app to refresh its own launcher after a branding case change.
                || !previous
                    .strip_prefix(DESKTOP_ENTRY_PREFIX)
                    .and_then(|header| header.get(..MANAGED_ENTRY_BRAND.len()))
                    .is_some_and(|brand| brand.eq_ignore_ascii_case(MANAGED_ENTRY_BRAND))
                || previous == entry
            {
                return Ok(());
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return write_new_entry(path, entry)
        }
        Err(error) => return Err(error),
    }

    let temporary = applications.join(format!(
        ".speakex-{}-{}.desktop",
        std::process::id(),
        handle_token()
    ));
    write_new_entry(&temporary, entry)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(temporary);
        return Err(error);
    }
    Ok(())
}

fn write_new_entry(path: &Path, entry: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    if let Err(error) = file.write_all(entry.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

fn desktop_exec(executable: &Path) -> io::Result<String> {
    let path = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .filter(|_| executable.is_absolute())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid desktop executable path",
            )
        })?;
    let mut quoted = String::from("\"");
    for character in path.chars() {
        match character {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                quoted.push_str(r"\\");
                quoted.push(character);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    Ok(quoted)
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
    fn requests_listen_to_the_exact_path_before_calling_the_portal() {
        assert_eq!(
            request_path(":1.42", "speakex_7"),
            "/org/freedesktop/portal/desktop/request/1_42/speakex_7"
        );
    }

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

    #[test]
    fn desktop_entry_escapes_fields_and_reserved_exec_characters() {
        assert_eq!(
            desktop_exec(Path::new("/tmp/SpeakeX beta%25")).unwrap(),
            "\"/tmp/SpeakeX beta%%25\""
        );
        assert!(desktop_exec(Path::new("/tmp/speakex\nName=Other")).is_err());
    }
    #[test]
    fn updates_only_launchers_managed_by_speakex() {
        let dir = std::env::temp_dir().join(format!(
            "speakex-desktop-test-{}-{}",
            std::process::id(),
            handle_token()
        ));
        let path = dir.join("com.rafaself.speakex.desktop");
        let original =
            format!("{DESKTOP_ENTRY_PREFIX}{MANAGED_ENTRY_BRAND}Exec=\"/tmp/speakex\"\n");
        let updated = format!("{DESKTOP_ENTRY_PREFIX}{MANAGED_ENTRY_BRAND}Exec=\"/new/speakex\"\n");
        write_desktop_entry(&path, &original).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        fs::write(&path, original.replace("SpeakeX", "speakex")).unwrap();
        write_desktop_entry(&path, &updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), updated);
        fs::write(&path, "Custom launcher").unwrap();
        write_desktop_entry(&path, &updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "Custom launcher");
        fs::remove_dir_all(dir).unwrap();
    }
}
