//! The keys a page can be sent, with the numbers a browser knows them by.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// A key without a letter of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
pub(crate) enum Key {
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Space,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
}

impl Key {
    /// The two events of one press.
    pub(crate) fn press(self) -> [Value; 2] {
        let (name, code, text) = match self {
            Self::Enter => ("Enter", 13, "\r"),
            Self::Tab => ("Tab", 9, ""),
            Self::Escape => ("Escape", 27, ""),
            Self::Backspace => ("Backspace", 8, ""),
            Self::Delete => ("Delete", 46, ""),
            Self::Space => (" ", 32, " "),
            Self::ArrowUp => ("ArrowUp", 38, ""),
            Self::ArrowDown => ("ArrowDown", 40, ""),
            Self::ArrowLeft => ("ArrowLeft", 37, ""),
            Self::ArrowRight => ("ArrowRight", 39, ""),
            Self::Home => ("Home", 36, ""),
            Self::End => ("End", 35, ""),
            Self::PageUp => ("PageUp", 33, ""),
            Self::PageDown => ("PageDown", 34, ""),
        };
        let place = if name == " " { "Space" } else { name };
        let kind = if text.is_empty() { "rawKeyDown" } else { "keyDown" };
        let mut down = json!({ "type": kind, "key": name, "code": place, "windowsVirtualKeyCode": code });
        if !text.is_empty() {
            down["text"] = json!(text);
        }
        [
            down,
            json!({ "type": "keyUp", "key": name, "code": place, "windowsVirtualKeyCode": code }),
        ]
    }
}
