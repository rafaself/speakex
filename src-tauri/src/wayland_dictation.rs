use crate::live_preview::ExternalPreview;
use std::collections::VecDeque;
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
const TEXT_UPDATE_TIMEOUT: Duration = Duration::from_millis(100);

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

    fn supports_text_insertion(&self, connection: &Connection) -> bool {
        connection
            .call_method(
                Some(self.bus.as_str()),
                &self.path,
                Some(ACCESSIBLE),
                "GetInterfaces",
                &(),
            )
            .ok()
            .and_then(|reply| reply.body().deserialize::<Vec<String>>().ok())
            .is_some_and(|interfaces| {
                interfaces.iter().any(|interface| interface == TEXT)
                    && interfaces
                        .iter()
                        .any(|interface| interface == EDITABLE_TEXT)
            })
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
    phrase_start: usize,
    missed_text: bool,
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
            phrase_start: 0,
            missed_text: false,
            stopped: false,
        })
    }

    pub(crate) fn preview(&mut self, update: ExternalPreview<'_>) {
        let (text, complete) = match update {
            ExternalPreview::Stable(text) => (text, false),
            ExternalPreview::Completed(text) => (text, true),
        };
        let inserted_phrase = self.inserted[self.phrase_start..].trim_start();
        match word_suffix(text.trim(), inserted_phrase) {
            Some(suffix) if !suffix.is_empty() => {
                if inserted_phrase.is_empty() && !self.inserted.is_empty() {
                    self.insert(&format!(" {suffix}"));
                } else {
                    self.insert(suffix);
                }
            }
            // The next segment starts with fresh audio. Preserve any revised
            // words from this segment for the full transcript on the clipboard.
            None if complete => self.missed_text = true,
            _ => {}
        }
        if complete {
            self.phrase_start = self.inserted.len();
        }
    }

    pub(crate) fn finish(&mut self, transcript: &str) -> bool {
        // A full decode can revise earlier phrases. Append only an exact
        // continuation, so we never duplicate, replace, or delete live text.
        if self.missed_text {
            return false;
        }
        let transcript = transcript.trim();
        let suffix = if self.phrase_start < self.inserted.len() {
            word_suffix(transcript, &self.inserted)
        } else {
            transcript.strip_prefix(&self.inserted)
        };
        let Some(suffix) = suffix else {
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
        if !accepted {
            return None;
        }
        // Browsers can acknowledge the edit before their content process publishes it.
        let deadline = Instant::now() + TEXT_UPDATE_TIMEOUT;
        loop {
            let actual = node.number(connection, "CharacterCount")?;
            if actual == length {
                break;
            }
            if actual != self.length || Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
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

fn word_suffix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let suffix = text.strip_prefix(prefix)?;
    (prefix.is_empty()
        || suffix.is_empty()
        || suffix.starts_with(char::is_whitespace)
        || suffix.starts_with(['.', ',', '!', '?', ':', ';', '…']))
    .then_some(suffix)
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
            if !matches!(window.role(connection), Some(FRAME | WINDOW)) {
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
                    return (matches!(node.role(connection), Some(TEXT_BOX | ENTRY))
                        && node.supports_text_insertion(connection))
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

#[cfg(test)]
mod tests {
    use super::word_suffix;

    #[test]
    fn appends_only_a_whole_word_continuation() {
        assert_eq!(word_suffix("Olá mundo", ""), Some("Olá mundo"));
        assert_eq!(word_suffix("Olá mundo", "Olá"), Some(" mundo"));
        assert_eq!(word_suffix("Olá, mundo", "Olá"), Some(", mundo"));
        assert_eq!(word_suffix("Olá", "Olá"), Some(""));
        assert_eq!(word_suffix("Olá", "Olá mundo"), None);
        assert_eq!(word_suffix("Mundial", "Mundi"), None);
        assert_eq!(word_suffix("Olá mundo", "Tchau"), None);
    }
}
