//! The slash command list drawn above the prompt.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::{CommandSpec, slash_matches};
use crate::prompt::popup::{self, Popup};
use crate::store::AppState;
use crate::theme::Palette;

/// Returns the slash query when the whole prompt is `/` followed by word characters.
pub fn query(input: &str) -> Option<&str> {
    let rest = input.strip_prefix('/')?;
    if rest.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-') {
        Some(rest)
    } else {
        None
    }
}

/// Returns matching commands when the slash list should be open for `state`.
pub fn candidates(state: &AppState) -> Vec<&'static CommandSpec> {
    if state.view.slash_closed {
        return Vec::new();
    }
    let Some(q) = query(&state.view.input) else {
        return Vec::new();
    };
    slash_matches(q)
}

/// Draws the commands that match, over the prompt.
pub(super) fn draw(buf: &mut Buffer, prompt: Rect, state: &mut AppState, pal: Palette) {
    let found = candidates(state);
    if found.is_empty() {
        return;
    }
    let popup = Popup {
        title: "commands",
        rows: found
            .iter()
            .map(|command| (command.slash, command.description))
            .collect(),
        picked: state.view.slash_pick,
        names: 12,
    };
    for (place, index) in popup::draw(buf, prompt, &popup, pal) {
        state.add_hit(place, format!("slash:{}", found[index].slash));
    }
}

/// Returns the command currently selected in the slash list.
pub fn selected(state: &AppState) -> Option<&'static CommandSpec> {
    let all = candidates(state);
    if all.is_empty() {
        return None;
    }
    let k = state.view.slash_pick.min(all.len().saturating_sub(1));
    all.get(k).copied()
}
