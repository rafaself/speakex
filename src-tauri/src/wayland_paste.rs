use crate::{
    app_settings::{auto_paste_enabled, load_wayland_paste_token, save_wayland_paste_token},
    commands::settings::AutoPastePermission as Permission,
    linux_portal::{
        close_object, connect, create_session, desktop_proxy, handle_token, request, PortalError,
        Response, DESKTOP, SESSION,
    },
};
use std::{collections::HashMap, future::poll_fn, pin::Pin, task::Poll};
use tauri::{async_runtime, AppHandle, Emitter, Manager, Runtime};
use zbus::{
    export::futures_core::Stream,
    zvariant::{OwnedObjectPath, Value},
    Connection, Proxy,
};

const INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const STATUS_EVENT: &str = "wayland-paste-permission-changed";
const KEYBOARD: u32 = 1;
const PERSIST_UNTIL_REVOKED: u32 = 2;
const CONTROL_L: i32 = 0xffe3;
const V_KEY: i32 = b'v' as i32;
const PRESS: u32 = 1;
const RELEASE: u32 = 0;

#[derive(Default)]
pub(crate) struct WaylandPaste {
    session: async_runtime::Mutex<Option<Session>>,
}

struct Session {
    connection: Connection,
    portal: Proxy<'static>,
    path: OwnedObjectPath,
    listener: async_runtime::JoinHandle<()>,
}

impl Session {
    async fn close(self) {
        self.listener.abort();
        close_object(&self.connection, self.path.as_str(), SESSION).await;
    }

    async fn key(&self, keysym: i32, state: u32) -> zbus::Result<()> {
        let options = HashMap::<&str, Value<'_>>::new();
        self.portal
            .call(
                "NotifyKeyboardKeysym",
                &(&self.path, options, keysym, state),
            )
            .await
    }

    async fn paste(&self) -> zbus::Result<()> {
        self.key(CONTROL_L, PRESS).await?;
        let press = self.key(V_KEY, PRESS).await;
        let release = self.key(V_KEY, RELEASE).await;
        let modifier_release = self.key(CONTROL_L, RELEASE).await;
        press.and(release).and(modifier_release)
    }
}

impl WaylandPaste {
    pub(crate) async fn permission(&self) -> Permission {
        if self.session.lock().await.is_some() {
            Permission::Ready
        } else {
            Permission::NeedsPermission
        }
    }

    pub(crate) async fn authorize<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), String> {
        let mut session = self.session.lock().await;
        if !auto_paste_enabled(app)? || session.is_some() {
            return Ok(());
        }

        publish(app, Permission::Requesting);
        let previous_token = load_wayland_paste_token(app);
        let next_token = match start_session(app, previous_token.as_deref()).await {
            Ok((started, token)) => {
                *session = Some(started);
                token
            }
            Err(PortalError::Unavailable(detail)) => {
                eprintln!("Wayland keyboard permission is unavailable: {detail}");
                None
            }
            Err(PortalError::Bus(error)) => {
                eprintln!("Wayland keyboard portal request failed: {error}");
                None
            }
            Err(PortalError::Cancelled) => None,
        };

        // Only a new portal response can supply a reusable token.
        if let Err(error) = save_wayland_paste_token(app, next_token) {
            eprintln!("Failed to save the Wayland keyboard permission token: {error}");
        }
        publish(
            app,
            if session.is_some() {
                Permission::Ready
            } else {
                Permission::NeedsPermission
            },
        );
        Ok(())
    }

    pub(crate) async fn disable<R: Runtime>(&self, app: &AppHandle<R>) {
        let mut session = self.session.lock().await;
        if let Some(previous) = session.take() {
            previous.close().await;
        }
        if let Err(error) = save_wayland_paste_token(app, None) {
            eprintln!("Failed to clear the Wayland keyboard permission token: {error}");
        }
        publish(app, Permission::NeedsPermission);
    }

    pub(crate) async fn paste<R: Runtime>(&self, app: &AppHandle<R>) -> Result<bool, String> {
        // Never wait for an in-progress permission prompt to finish a recording.
        let Ok(mut session) = self.session.try_lock() else {
            return Ok(false);
        };
        let Some(active) = session.as_ref() else {
            return Ok(false);
        };
        if !auto_paste_enabled(app)? || !crate::notifications::is_main_window_inactive(app)? {
            return Ok(false);
        }
        if let Err(error) = active.paste().await {
            eprintln!("Wayland keyboard session could not send the paste shortcut: {error}");
            if let Some(previous) = session.take() {
                previous.close().await;
            }
            publish(app, Permission::NeedsPermission);
            return Ok(false);
        }
        Ok(true)
    }
}

fn publish<R: Runtime>(app: &AppHandle<R>, permission: Permission) {
    let _ = app.emit(STATUS_EVENT, permission);
}

async fn start_session<R: Runtime>(
    app: &AppHandle<R>,
    restore_token: Option<&str>,
) -> Result<(Session, Option<String>), PortalError> {
    let connection = connect(app).await?;
    let portal = desktop_proxy(&connection, INTERFACE).await?;
    let path = create_session(&connection, &portal).await?;

    let setup = async {
        let native_session = Proxy::new(&connection, DESKTOP, path.as_str(), SESSION).await?;
        let closed = native_session.receive_signal("Closed").await?;
        let bus = Proxy::new(
            &connection,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .await?;
        let owner = bus
            .receive_signal_with_args("NameOwnerChanged", &[(0, DESKTOP)])
            .await?;

        let handle = handle_token();
        request(
            &connection,
            &portal,
            "SelectDevices",
            &handle,
            &(&path, device_options(&handle, restore_token)),
        )
        .await?;

        let handle = handle_token();
        let options = HashMap::from([("handle_token", Value::from(handle.as_str()))]);
        let mut response = request(
            &connection,
            &portal,
            "Start",
            &handle,
            &(&path, "", options),
        )
        .await?;
        if !granted_keyboard(&mut response) {
            return Err(PortalError::Cancelled);
        }

        let new_token = response
            .remove("restore_token")
            .and_then(|value| String::try_from(value).ok());
        Ok((closed, owner, new_token))
    }
    .await;

    let (mut closed, mut owner, new_token) = match setup {
        Ok(started) => started,
        Err(error) => {
            close_object(&connection, path.as_str(), SESSION).await;
            return Err(error);
        }
    };

    let app = app.clone();
    let observed_path = path.clone();
    let listener = async_runtime::spawn(async move {
        poll_fn(|cx| {
            if Pin::new(&mut closed).poll_next(cx).is_ready()
                || Pin::new(&mut owner).poll_next(cx).is_ready()
            {
                return Poll::Ready(());
            }
            Poll::Pending
        })
        .await;
        let service = app.state::<WaylandPaste>();
        let mut session = service.session.lock().await;
        if session
            .as_ref()
            .is_some_and(|session| session.path == observed_path)
        {
            session.take();
            publish(&app, Permission::NeedsPermission);
        }
    });
    Ok((
        Session {
            connection,
            portal,
            path,
            listener,
        },
        new_token,
    ))
}

fn device_options<'a>(
    handle: &'a str,
    restore_token: Option<&'a str>,
) -> HashMap<&'static str, Value<'a>> {
    let mut options = HashMap::from([
        ("handle_token", Value::from(handle)),
        ("types", Value::from(KEYBOARD)),
        ("persist_mode", Value::from(PERSIST_UNTIL_REVOKED)),
    ]);
    if let Some(token) = restore_token {
        options.insert("restore_token", Value::from(token));
    }
    options
}

fn granted_keyboard(response: &mut Response) -> bool {
    response
        .remove("devices")
        .and_then(|value| u32::try_from(value).ok())
        == Some(KEYBOARD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_only_keyboard_and_reuses_a_saved_portal_token() {
        let options = device_options("request", Some("saved"));
        assert_eq!(u32::try_from(&options["types"]).unwrap(), KEYBOARD);
        assert_eq!(u32::try_from(&options["persist_mode"]).unwrap(), 2);
        assert_eq!(
            <&str>::try_from(&options["restore_token"]).unwrap(),
            "saved"
        );
        assert!(!device_options("request", None).contains_key("restore_token"));
    }

    #[test]
    fn requires_a_keyboard_only_grant() {
        for (devices, allowed) in [(0_u32, false), (1, true), (2, false), (3, false)] {
            let mut response = HashMap::from([("devices".into(), devices.into())]);
            assert_eq!(granted_keyboard(&mut response), allowed);
        }
        assert!(!granted_keyboard(&mut HashMap::new()));
    }
}
