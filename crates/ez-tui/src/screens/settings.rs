//! Settings: every choice in one list, applied as it is changed, and below it whether the setup works.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Segs, pad, wrap_text};
use crate::preferences::PREFERENCES;
use crate::screens::sheet::{Item, Sheet, draw_items};
use crate::store::AppState;
use crate::styles::ELEMENTS;
use crate::theme::{Hue, Palette};

/// Cells for the names, so the values stand under each other.
const NAMES: usize = 18;
/// Cells for the values.
const VALUES: usize = 30;

/// The least room for a word about each setting.
const NOTES_FROM: usize = 80;

/// Draws the list over what is behind it.
pub fn draw_settings(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let sheet = Sheet {
        title: "settings",
        hue: Hue::Vio,
        width: 100,
        ask: None,
        note: "~/.config/ezcode/config.jsonc",
        keys: &[
            ("⏎", "change", "key:change"),
            ("r", "check again", "key:rerun"),
            ("↑↓", "move", ""),
        ],
    };
    let room = usize::from(area.width.saturating_sub(8)).min(94);
    let items = items(state, room, pal);
    let list = sheet.open(buf, area, items.len(), state, pal);
    draw_items(buf, list, &items, state, pal);
}

fn head(title: &str, pal: Palette) -> Item {
    Item::Head(vec![(title.to_owned(), pal.vio())], Segs::new())
}

fn items(state: &AppState, room: usize, pal: Palette) -> Vec<Item> {
    let choice = |index: usize, name: &str, value: &str, note: &str| {
        let mut left = vec![(pad(name, NAMES), pal.text()), (pad(value, VALUES), pal.acc_bold())];
        if room >= NOTES_FROM {
            left.push((note.to_owned(), pal.dim()));
        }
        Item::Row(left, Segs::new(), format!("setting:{index}"))
    };
    let mut items = vec![head("ez", pal)];
    for (index, preference) in PREFERENCES.iter().enumerate() {
        items.push(choice(
            index,
            preference.name,
            (preference.value)(state),
            preference.note,
        ));
    }
    items.extend([Item::Gap, head("how a session is drawn", pal)]);
    for (index, element) in ELEMENTS.iter().enumerate() {
        let options = element.options();
        let (value, note) = options.get(element.chosen(&state.styles)).copied().unwrap_or_default();
        items.push(choice(PREFERENCES.len() + index, element.name(), value, note));
    }
    items.extend([Item::Gap, head("setup check", pal)]);
    if state.doctor_rows.is_empty() {
        items.push(Item::Text(vec![("Looking.".to_owned(), pal.dim())], Segs::new()));
    }
    let keyless = state.doctor_rows.iter().filter(|check| check.2 == "info").count();
    for (_, name, status, detail) in state.doctor_rows.iter().filter(|check| check.2 != "info") {
        let (mark, style) = match *status {
            "pass" => ("✓ ", pal.ok()),
            "warn" => ("! ", pal.warn()),
            _ => ("✗ ", pal.err()),
        };
        let words = if *status == "pass" { pal.dim() } else { style };
        let mut lines = wrap_text(detail, room.saturating_sub(NAMES + 2).max(10)).into_iter();
        let left = vec![
            (mark.to_owned(), style),
            (pad(name, NAMES), pal.text()),
            (lines.next().unwrap_or_default(), words),
        ];
        items.push(Item::Row(left, Segs::new(), "key:rerun".to_owned()));
        items.extend(lines.map(|line| Item::Under(vec![(pad("", NAMES + 2) + &line, words)])));
    }
    if keyless > 0 {
        let left = vec![
            ("· ".to_owned(), pal.line()),
            (pad("providers", NAMES), pal.text()),
            (format!("{keyless} without a key"), pal.dim()),
        ];
        items.push(Item::Row(
            left,
            vec![("/login".to_owned(), pal.cyan())],
            "models:login".to_owned(),
        ));
    }
    items
}
