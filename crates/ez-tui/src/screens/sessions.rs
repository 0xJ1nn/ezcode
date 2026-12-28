//! Sessions (`^s`): every session in one list, the open ones first.

use ez_protocol::SavedSession;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::input::actions::found_sessions;
use crate::kit::{Segs, clip, tilde};
use crate::screens::session_rows::standing;
use crate::screens::sheet::{Item, Sheet, draw_items};
use crate::store::AppState;
use crate::styles::tabs::mark;
use crate::theme::{Hue, Palette};

/// The least width with room for the folder and the model.
const ROOMY: u16 = 90;

/// Draws the list over what is behind it.
pub fn draw_sessions(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let mut items = Vec::new();
    let mut last = None;
    for index in found_sessions(state) {
        let saved = &state.sessions[index];
        let is_open = state.sessions_open().any(|view| view.id == saved.id);
        if last != Some(is_open) {
            if last.is_some() {
                items.push(Item::Gap);
            }
            let title = if is_open { "open" } else { "earlier" };
            items.push(Item::Head(vec![(title.to_owned(), pal.vio())], Segs::new()));
            last = Some(is_open);
        }
        items.push(row(state, saved, area.width >= ROOMY, pal));
    }
    if items.is_empty() {
        let words = if state.sessions.is_empty() {
            "No sessions yet."
        } else {
            "Nothing fits."
        };
        items.push(Item::Text(vec![(words.to_owned(), pal.dim())], Segs::new()));
    }
    let count = match state.sessions.len() {
        1 => "1 session".to_owned(),
        many => format!("{many} sessions"),
    };
    let sheet = Sheet {
        title: "sessions",
        hue: Hue::Vio,
        width: 104,
        ask: Some("type to search titles, folders and models"),
        note: &count,
        keys: &[
            ("⏎", "open", "key:resume"),
            ("alt+f", "fork", "key:fork"),
            ("alt+x", "delete", "key:delete"),
        ],
    };
    let list = sheet.open(buf, area, items.len(), state, pal);
    draw_items(buf, list, &items, state, pal);
}

fn row(state: &AppState, saved: &SavedSession, roomy: bool, pal: Palette) -> Item {
    let open = state.sessions_open().find(|view| view.id == saved.id);
    let (sign, hue) = open.map_or(('·', Hue::Line), |view| mark(state, view));
    let left = vec![
        (format!("{sign} "), pal.fg(pal.hue_color(hue))),
        (saved.title.clone(), pal.ink()),
    ];
    let mut right = Vec::new();
    if roomy {
        let model = saved.model.rsplit('/').next().unwrap_or_default();
        right.push((
            format!("{}   {}   ", clip(&tilde(&saved.folder), 24), clip(model, 22)),
            pal.dim(),
        ));
    }
    let (now, style) = standing(state, saved, pal);
    right.push((format!("{now:>9}"), style));
    Item::Row(left, right, format!("home:session:{}", saved.id))
}
