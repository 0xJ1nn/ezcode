//! What is left in the shell when ez ends.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fmt_short, put_str};
use crate::store::AppState;
use crate::theme::Palette;

/// Formats the plain-text exit recap printed into shell scrollback after quitting.
pub fn format_exit_recap(state: &AppState) -> String {
    let view = &state.view;
    if view.turns() == 0 {
        return String::new();
    }
    let usage = view.usage;
    let mut tokens = fmt_short(usage.input_tokens + usage.output_tokens + usage.cache_read_tokens);
    if let Some(cached) = view.cache_percent() {
        tokens.push_str(&format!(" · {cached}% from cache"));
    }
    if let Some(cost) = view.cost() {
        tokens.push_str(&format!(" · ${cost:.4}"));
    }
    format!(
        "›ez session ended · {}\n  model     {}/{}\n  tokens    {tokens}\n  turns     {}\n  go on     ez --resume {}\n",
        view.title,
        view.model.provider,
        view.model.id,
        view.turns(),
        view.id
    )
}

/// Renders the Exit recap screen inside a frame (for snapshot testing).
pub fn draw_exit_recap(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let recap = format_exit_recap(state);
    for (idx, line) in recap.lines().enumerate() {
        let y = area.y + idx as u16;
        if y >= area.bottom() {
            break;
        }
        put_str(buf, area.x, y, area.width, line, pal.ink());
    }
}
