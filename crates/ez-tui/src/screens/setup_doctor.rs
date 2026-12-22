//! Doctor diagnostics and Exit recap screens.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fmt_short, put_str, rounded_box};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::Palette;

/// Renders the `ez doctor` screen showing terminal and setup check results.
pub fn draw_doctor(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[("r", "run again", "key:rerun"), ("esc", "back", "key:back")],
        state,
        pal,
    );
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("doctor", pal.ink_bold())],
        &[],
    );
    if state.doctor_rows.is_empty() {
        put_str(
            buf,
            inner.x + 2,
            inner.y + 2,
            inner.width.saturating_sub(4),
            "No checks run yet.",
            pal.dim(),
        );
        return;
    }
    for (idx, (group, name, status, detail)) in state.doctor_rows.iter().enumerate() {
        let y = inner.y + 2 + idx as u16;
        if y >= inner.bottom().saturating_sub(1) {
            break;
        }
        let (mark, style) = match *status {
            "pass" => ("✓", pal.ok()),
            "warn" => ("!", pal.warn()),
            _ => ("✗", pal.err()),
        };
        put_str(buf, inner.x + 2, y, 10, group, pal.dim());
        put_str(buf, inner.x + 12, y, 2, mark, style);
        put_str(buf, inner.x + 14, y, 24, name, pal.ink());
        put_str(buf, inner.x + 38, y, inner.width.saturating_sub(40), detail, pal.dim());
    }
}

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
