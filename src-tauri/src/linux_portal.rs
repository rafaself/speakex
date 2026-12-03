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
use tauri::{async_runtime, AppHandle, Manager, Runtime};
use zbus::{
    export::futures_core::Stream,
    proxy::{CacheProperties, SignalStream},
    zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value},
    Connection, Proxy,
};

pub(crate) const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
pub(crate) const SESSION: &str = "org.freedesktop.portal.Session";
const REQUEST: &str = "org.freedesktop.portal.Request";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const MANAGED_ENTRY_HEADER: &str =
    "[Desktop Entry]\nType=Application\nName=SpeakeX\nX-SpeakeX-Managed=true\n";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

pub(crate) type Response = HashMap<String, OwnedValue>;

#[derive(Debug)]
pub(crate) enum PortalError {
    Cancelled,
    Unavailable(String),
    Bus(zbus::Error),
}

impl From<zbus::Error> for PortalError {
    fn from(error: zbus::Error) -> Self {
        Self::Bus(error)
    }
}

pub(crate) async fn connect<R: Runtime>(app: &AppHandle<R>) -> Result<Connection, PortalError> {
    let connection = zbus::connection::Builder::session()?
        .method_timeout(Duration::from_secs(10))
        .build()
        .await?;
    register_app_identity(app, &connection).await?;
    Ok(connection)
}

pub(crate) async fn create_session(
    connection: &Connection,
    portal: &Proxy<'_>,
) -> Result<OwnedObjectPath, PortalError> {
    let token = handle_token();
    let session_token = format!("{token}_session");
    let options = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("session_handle_token", Value::from(session_token.as_str())),
    ]);
    let mut response = request(connection, portal, "CreateSession", &token, &(options,)).await?;
    response
        .remove("session_handle")
        .and_then(|value| String::try_from(value).ok()) // The portal returns a string.
        .and_then(|path| OwnedObjectPath::try_from(path).ok())
        .ok_or_else(|| {
            PortalError::Unavailable("The desktop did not create a portal session.".into())
        })
}

pub(crate) async fn desktop_proxy(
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

pub(crate) fn handle_token() -> String {
    format!("speakex_{}", NEXT_HANDLE.fetch_add(1, Ordering::Relaxed))
}

fn request_path(sender: &str, token: &str) -> String {
    format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        sender.trim_start_matches(':').replace('.', "_")
    )
}

pub(crate) async fn request(
    connection: &Connection,
    proxy: &Proxy<'_>,
    method: &str,
    token: &str,
    arguments: &(impl serde::Serialize + DynamicType + Sync),
) -> Result<Response, PortalError> {
    let sender = connection.unique_name().ok_or_else(|| {
        PortalError::Unavailable("The desktop session bus is unavailable.".into())
    })?;
    let path = request_path(sender.as_str(), token);
    let request_proxy = Proxy::new(connection, DESKTOP, path.as_str(), REQUEST).await?;
    let mut responses = request_proxy.receive_signal("Response").await?;
    let returned_path: OwnedObjectPath = proxy.call(method, arguments).await?;
    if returned_path.as_str() != path {
        close_object(connection, returned_path.as_str(), REQUEST).await;
        return Err(PortalError::Unavailable(
            "The desktop returned an unexpected portal request.".into(),
        ));
    }

    let Some(message) = first_response(&mut responses).await else {
        close_object(connection, path.as_str(), REQUEST).await;
        return Err(PortalError::Unavailable(
            "The desktop permission request timed out.".into(),
        ));
    };
    let (code, results) = message.body().deserialize::<(u32, Response)>()?;
    match code {
        0 => Ok(results),
        1 => Err(PortalError::Cancelled),
        _ => Err(PortalError::Unavailable(
            "The desktop declined the portal request.".into(),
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

pub(crate) async fn close_object(connection: &Connection, path: &str, interface: &str) {
    let _ = connection
        .call_method(Some(DESKTOP), path, Some(interface), "Close", &())
        .await;
}

async fn register_app_identity<R: Runtime>(
    app: &AppHandle<R>,
    connection: &Connection,
) -> Result<(), PortalError> {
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
        PortalError::Unavailable("SpeakeX could not register its desktop launcher. Check your local applications directory and try again.".into())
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
    let entry = format!("{MANAGED_ENTRY_HEADER}Exec={exec}\nNoDisplay=true\nTerminal=false\n");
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
                || !previous.starts_with(MANAGED_ENTRY_HEADER)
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
        let original = format!("{MANAGED_ENTRY_HEADER}Exec=\"/tmp/speakex\"\n");
        let updated = format!("{MANAGED_ENTRY_HEADER}Exec=\"/new/speakex\"\n");
        write_desktop_entry(&path, &original).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        write_desktop_entry(&path, &updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), updated);
        let differently_named = original.replace("SpeakeX", "SpeakEx");
        fs::write(&path, &differently_named).unwrap();
        write_desktop_entry(&path, &updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), differently_named);
        fs::write(&path, "Custom launcher").unwrap();
        write_desktop_entry(&path, &updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "Custom launcher");
        fs::remove_dir_all(dir).unwrap();
    }
}
