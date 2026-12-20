//! Keys help, Doctor diagnostics, and Exit recap screens.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::commands::COMMANDS;
use crate::kit::{dim_backdrop, put_str, rounded_box};
use crate::screens::header::{draw_header, draw_keys};
use crate::screens::session::draw_session;
use crate::store::AppState;
use crate::theme::Palette;

/// Renders the Keys reference dialog (`?` / `F1`).
pub fn draw_keys_help(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_session(buf, area, state, pal);
    dim_backdrop(buf, pal);
    let w = 86_u16.min(area.width.saturating_sub(2)).max(24);
    let h = 28_u16.min(area.height.saturating_sub(2)).max(10);
    let inner = rounded_box(
        buf,
        Rect::new(
            area.x + area.width.saturating_sub(w) / 2,
            area.y + area.height.saturating_sub(h) / 2,
            w,
            h,
        ),
        pal.ink(),
        pal.ink(),
        &[("keys", pal.ink_bold())],
        &[("esc", pal.ink_bold()), (" close", pal.dim())],
    );
    let two_cols = inner.width >= 66;
    let col_w = if two_cols { inner.width / 2 - 1 } else { inner.width };
    for (idx, cmd) in COMMANDS.iter().enumerate() {
        let (x, y) = if two_cols {
            let half = COMMANDS.len().div_ceil(2);
            if idx < half {
                (inner.x + 1, inner.y + 1 + idx as u16)
            } else {
                (inner.x + col_w + 2, inner.y + 1 + (idx - half) as u16)
            }
        } else {
            (inner.x + 1, inner.y + 1 + idx as u16)
        };
        if y >= inner.bottom() {
            continue;
        }
        put_str(buf, x, y, 12, cmd.key, pal.ink_bold());
        put_str(buf, x + 12, y, col_w.saturating_sub(13), cmd.label, pal.ink());
    }
}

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
    let total_tok = state.usage.input_tokens + state.usage.output_tokens + state.usage.cache_read_tokens;
    let denom = state.usage.input_tokens + state.usage.cache_read_tokens;
    let hit = if denom == 0 {
        0.0
    } else {
        (state.usage.cache_read_tokens as f64 / denom as f64) * 100.0
    };
    format!(
        "›ez session ended · {}\n  model     {}/{}\n  tokens    {} ({:.0}% cache hits) · ${:.4}\n  turns     {}\n",
        state.session_title,
        state.model.provider,
        state.model.id,
        total_tok,
        hit,
        state.cost_usd,
        state.rewind_turns.len()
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
