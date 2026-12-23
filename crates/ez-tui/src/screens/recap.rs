//! What is left in the shell when ez ends.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fmt_short, put_str};
use crate::store::AppState;
use crate::theme::Palette;

/// How to reach the sessions that were kept running.
const BACKGROUND: &str = "  running   {} in background\n  see them  ez server\n  stop them ez server stop\n";

/// Formats the plain-text exit recap printed into shell scrollback after quitting.
pub fn format_exit_recap(state: &AppState) -> String {
    let view = &state.view;
    let kept = match state.kept_running {
        0 => String::new(),
        1 => BACKGROUND.replace("{}", "1 session"),
        many => BACKGROUND.replace("{}", &format!("{many} sessions")),
    };
    if view.turns() == 0 {
        return kept;
    }
    let ended = if state.kept_running > 0 && view.is_busy() {
        "running in background"
    } else {
        "ended"
    };
    let usage = view.usage;
    let mut tokens = fmt_short(usage.input_tokens + usage.output_tokens + usage.cache_read_tokens);
    if let Some(cached) = view.cache_percent() {
        tokens.push_str(&format!(" · {cached}% from cache"));
    }
    if let Some(cost) = view.cost() {
        tokens.push_str(&format!(" · ${cost:.4}"));
    }
    format!(
        "›ez session {ended} · {}\n  model     {}/{}\n  tokens    {tokens}\n  turns     {}\n  go on     ez --resume {}\n{kept}",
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
