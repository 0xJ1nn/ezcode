//! The model list: every model of the connected providers, and below them every provider to connect.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::screens::pick_list::draw_lines;
use crate::screens::sheet::Sheet;
use crate::store::AppState;
use crate::store::connect::ConnectField;
use crate::store::picks::{PickRow, rows};
use crate::theme::{Hue, Palette};

/// Draws the list over what is behind it.
pub fn draw_models(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let lines = state.pick_lines();
    let note = if state.query.trim().is_empty() {
        let connected = format!("{} connected", state.connected().len());
        match state.catalog.checked_at.filter(|_| state.now_unix > 0) {
            Some(at) => format!("{connected} · updated {}", ago(state.now_unix.saturating_sub(at))),
            None => connected,
        }
    } else {
        let found = rows(&lines).filter(|row| matches!(row, PickRow::Model(_))).count();
        if found == 1 {
            "1 model".to_owned()
        } else {
            format!("{found} models")
        }
    };
    let enter = match (&state.connect, state.picked_row()) {
        (Some(form), _) if form.field == ConnectField::Key => "connect",
        (Some(_), _) => "next",
        (None, Some(PickRow::Provider(_) | PickRow::NewServer)) => "add a key",
        (None, _) => "use",
    };
    let oauth_openai = state.connect.as_ref().is_some_and(|f| f.provider_name() == "openai")
        || matches!(state.picked_row(), Some(PickRow::Provider(ref p)) if p == "openai");
    let leave = if state.connect.is_some() {
        ("esc", "back", "key:back")
    } else {
        ("tab", "next part", "models:part")
    };
    let mut keys = vec![("⏎", enter, "models:use")];
    if oauth_openai {
        keys.push(("^l", "ChatGPT sign-in", "models:oauth"));
    }
    if state.connect.is_none() {
        keys.push(("^r", "refresh", "models:refresh"));
    }
    keys.push(leave);
    keys.push(("↑↓", "move", ""));
    let sheet = Sheet {
        title: "model",
        hue: Hue::Cyan,
        width: 88,
        ask: Some("type to search models and providers"),
        note: &note,
        keys: &keys,
    };
    let list = sheet.open(buf, area, lines.len(), state, pal);
    draw_lines(buf, list, &lines, state, pal);
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "just now".to_owned(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}
