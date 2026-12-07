use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use zbus::{
    blocking::{connection::Builder, Connection},
    zvariant::{OwnedObjectPath, OwnedValue},
};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const ACTIVE: u32 = 1 << 1;
const EDITABLE: u32 = 1 << 7;
const FOCUSED: u32 = 1 << 12;
const SENSITIVE: u32 = 1 << 24;
const SHOWING: u32 = 1 << 25;
const ENTRY_STATES: u32 = EDITABLE | FOCUSED | SENSITIVE | SHOWING;
const FRAME: u32 = 23;
const TEXT_BOX: u32 = 61;
const WINDOW: u32 = 69;
const ENTRY: u32 = 79;
const CALL_TIMEOUT: Duration = Duration::from_millis(75);
const DISCOVERY_TIMEOUT: Duration = Duration::from_millis(250);
const NODE_LIMIT: usize = 160;

#[derive(Clone)]
struct Accessible {
    bus: String,
    path: OwnedObjectPath,
}

impl Accessible {
    fn children(&self, connection: &Connection) -> Option<Vec<Self>> {
        let reply = connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(ACCESSIBLE),
                "GetChildren",
                &(),
            )
            .ok()?;
        let children: Vec<(String, OwnedObjectPath)> = reply.body().deserialize().ok()?;
        Some(
            children
                .into_iter()
                .take(NODE_LIMIT)
                .map(|(bus, path)| Self { bus, path })
                .collect(),
        )
    }

    fn role(&self, connection: &Connection) -> Option<u32> {
        connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(ACCESSIBLE),
                "GetRole",
                &(),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    }

    fn has_states(&self, connection: &Connection, required: u32) -> bool {
        let bits = connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(ACCESSIBLE),
                "GetState",
                &(),
            )
            .ok()
            .and_then(|reply| reply.body().deserialize::<Vec<u32>>().ok());
        bits.and_then(|bits| bits.first().copied())
            .is_some_and(|states| states & required == required)
    }

    fn is_gtk(&self, connection: &Connection) -> Option<bool> {
        let reply = connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(ACCESSIBLE),
                "GetAttributes",
                &(),
            )
            .ok()?;
        let attributes: HashMap<String, String> = reply.body().deserialize().ok()?;
        Some(
            attributes
                .get("toolkit")
                .is_some_and(|toolkit| toolkit == "GTK"),
        )
    }

    fn number(&self, connection: &Connection, property: &str) -> Option<i32> {
        let reply = connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(PROPERTIES),
                "Get",
                &(TEXT, property),
            )
            .ok()?;
        i32::try_from(reply.body().deserialize::<OwnedValue>().ok()?).ok()
    }
}

/// All writes are addressed to the original AT-SPI object. A subsequent focus
/// change can never reroute the D-Bus call to the newly focused field.
pub(crate) struct DictationTarget {
    connection: Connection,
    window: Accessible,
    field: Accessible,
    position: i32,
    length: i32,
    inserted: String,
    stopped: bool,
}

impl DictationTarget {
    pub(crate) fn stop(&mut self) {
        self.stopped = true;
    }

    pub(crate) fn capture() -> Option<Self> {
        let deadline = Instant::now() + DISCOVERY_TIMEOUT;
        let desktop = Builder::session()
            .ok()?
            .method_timeout(CALL_TIMEOUT)
            .build()
            .ok()?;
        let address: String = desktop
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        let connection = Builder::address(address.as_str())
            .ok()?
            .method_timeout(CALL_TIMEOUT)
            .build()
            .ok()?;
        let root = Accessible {
            bus: "org.a11y.atspi.Registry".into(),
            path: OwnedObjectPath::try_from(ROOT).ok()?,
        };
        let (window, field) = find_field(&connection, root, deadline)?;
        let process: u32 = connection
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "GetConnectionUnixProcessID",
                &field.bus,
            )
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        if process == std::process::id() {
            return None;
        }
        let position = field.number(&connection, "CaretOffset")?;
        let length = field.number(&connection, "CharacterCount")?;
        (0..=length).contains(&position).then_some(Self {
            connection,
            window,
            field,
            position,
            length,
            inserted: String::new(),
            stopped: false,
        })
    }

    pub(crate) fn phrase(&mut self, phrase: &str) {
        let phrase = phrase.trim();
        if !phrase.is_empty() {
            let space = if self.inserted.is_empty() { "" } else { " " };
            self.insert(&format!("{space}{phrase}"));
        }
    }

    pub(crate) fn finish(&mut self, transcript: &str) -> bool {
        // A full decode can revise earlier phrases. Append only an exact
        // continuation, so we never duplicate, replace, or delete live text.
        let Some(suffix) = transcript.trim().strip_prefix(self.inserted.as_str()) else {
            return false;
        };
        if suffix.is_empty() {
            return !self.inserted.is_empty();
        }
        self.insert(suffix)
    }

    fn insert(&mut self, text: &str) -> bool {
        if self.stopped {
            return false;
        }
        let inserted = self.insert_checked(text).is_some();
        self.stopped = !inserted;
        inserted
    }

    fn insert_checked(&mut self, text: &str) -> Option<()> {
        let bytes = i32::try_from(text.len()).ok()?;
        let chars = i32::try_from(text.chars().count()).ok()?;
        let cursor = self.position.checked_add(chars)?;
        let length = self.length.checked_add(chars)?;
        let node = &self.field;
        let connection = &self.connection;
        let selection: i32 = connection
            .call_method(
                Some(node.bus.as_str()),
                &node.path,
                Some(TEXT),
                "GetNSelections",
                &(),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        if selection != 0
            || node.number(connection, "CaretOffset") != Some(self.position)
            || node.number(connection, "CharacterCount") != Some(self.length)
            || !self.window.has_states(connection, ACTIVE | SHOWING)
            || !matches!(node.role(connection), Some(TEXT_BOX | ENTRY))
            || !node.has_states(connection, ENTRY_STATES)
        {
            return None;
        }
        let accepted: bool = connection
            .call_method(
                Some(node.bus.as_str()),
                &node.path,
                Some(EDITABLE_TEXT),
                "InsertText",
                &(self.position, text, bytes),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        if !accepted || node.number(connection, "CharacterCount") != Some(length) {
            return None;
        }
        self.inserted.push_str(text);
        // GTK can advance the caret during InsertText even when SetCaretOffset is unsupported.
        let current_position = node.number(connection, "CaretOffset")?;
        if current_position != cursor {
            if current_position != self.position
                || !self.window.has_states(connection, ACTIVE | SHOWING)
                || !node.has_states(connection, ENTRY_STATES)
            {
                return None;
            }
            let moved: bool = connection
                .call_method(
                    Some(node.bus.as_str()),
                    &node.path,
                    Some(TEXT),
                    "SetCaretOffset",
                    &cursor,
                )
                .ok()?
                .body()
                .deserialize()
                .ok()?;
            if !moved || node.number(connection, "CaretOffset") != Some(cursor) {
                return None;
            }
        }
        self.position = cursor;
        self.length = length;
        Some(())
    }
}

fn find_field(
    connection: &Connection,
    root: Accessible,
    deadline: Instant,
) -> Option<(Accessible, Accessible)> {
    for app in root.children(connection)? {
        if !app.bus.starts_with(':') || Instant::now() >= deadline {
            return None;
        }
        for window in app.children(connection).unwrap_or_default() {
            if Instant::now() >= deadline {
                return None;
            }
            if window.bus != app.bus || !window.has_states(connection, ACTIVE | SHOWING) {
                continue;
            }
            if !matches!(window.role(connection), Some(FRAME | WINDOW))
                || window.is_gtk(connection) != Some(true)
            {
                return None;
            }
            let mut nodes = VecDeque::from(window.children(connection)?);
            for _ in 0..NODE_LIMIT {
                let node = nodes.pop_front()?;
                if Instant::now() >= deadline {
                    return None;
                }
                if node.bus != window.bus {
                    continue;
                }
                if node.has_states(connection, ENTRY_STATES) {
                    return matches!(node.role(connection), Some(TEXT_BOX | ENTRY))
                        .then_some((window, node));
                }
                let capacity = NODE_LIMIT - nodes.len();
                nodes.extend(
                    node.children(connection)
                        .unwrap_or_default()
                        .into_iter()
                        .take(capacity),
                );
            }
            return None;
        }
    }
    None
}
