//! Sessions manager (`^s`) and Rewind dialog (`esc esc`) screens.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::input::actions::filtered_sessions;
use crate::kit::{button, put_center, put_right, put_segs, put_str, rounded_box};
use crate::screens::dialogs::center_dialog;
use crate::screens::header::{draw_header, draw_keys};
use crate::screens::session::draw_session;
use crate::store::AppState;
use crate::theme::Palette;

/// Renders the full Sessions manager and search screen (`^s`).
pub fn draw_sessions(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[
            ("⏎", "resume", "key:resume"),
            ("alt+f", "fork", "key:fork"),
            ("alt+x", "delete", "key:delete"),
            ("esc", "back", "key:back"),
        ],
        state,
        pal,
    );
    let inner = rounded_box(
        buf,
        Rect::new(area.x, area.y + 1, area.width, area.height - 2),
        pal.line(),
        pal.ink(),
        &[("sessions", pal.ink_bold())],
        &[],
    );
    let ph = if state.query.is_empty() {
        "search sessions"
    } else {
        state.query.as_str()
    };
    put_segs(
        buf,
        inner.x + 2,
        inner.y + 1,
        inner.width.saturating_sub(4),
        &[("▕ ", pal.line()), (ph, pal.dim()), ("▌ ▏", pal.acc())],
    );
    let list = filtered_sessions(state);
    if list.is_empty() {
        put_center(
            buf,
            inner.x,
            inner.width,
            inner.y + inner.height / 2,
            &[(
                if state.sessions.is_empty() {
                    "No sessions yet."
                } else {
                    "No matching sessions."
                },
                pal.ink(),
            )],
        );
        return;
    }
    for (idx, (_, title, model, turns)) in list.iter().enumerate() {
        let y = inner.y + 3 + idx as u16;
        if y >= inner.bottom().saturating_sub(2) {
            break;
        }
        let sel = idx == state.selected.min(list.len().saturating_sub(1));
        if sel {
            put_str(buf, inner.x + 1, y, 1, "›", pal.acc());
        }
        let meta = format!("{turns} turns · {model}");
        put_str(
            buf,
            inner.x + 3,
            y,
            inner.width.saturating_sub(28),
            title,
            if sel { pal.ink_bold() } else { pal.ink() },
        );
        put_right(buf, inner.right().saturating_sub(2), y, &[(&meta, pal.dim())]);
    }
}

/// Renders the Rewind dialog (`esc esc`) previewing turns to restore.
pub fn draw_rewind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_session(buf, area, state, pal);
    let inner = center_dialog(buf, area, 100, 24, "rewind", pal);
    if state.rewind_turns.is_empty() {
        put_center(
            buf,
            inner.x,
            inner.width,
            inner.y + inner.height / 2,
            &[("Nothing to rewind yet.", pal.ink())],
        );
        return;
    }
    for (idx, (turn, label)) in state.rewind_turns.iter().rev().enumerate() {
        let y = inner.y + 1 + idx as u16;
        if y >= inner.bottom().saturating_sub(3) {
            break;
        }
        let sel = idx == state.selected;
        if sel {
            put_str(buf, inner.x + 1, y, 1, "›", pal.acc());
        }
        let text = format!("{turn:>2}  {label}");
        put_str(
            buf,
            inner.x + 3,
            y,
            inner.width.saturating_sub(5),
            &text,
            if sel { pal.ink_bold() } else { pal.ink() },
        );
    }
    let bx = button(
        buf,
        inner.x + 2,
        inner.bottom().saturating_sub(1),
        "⏎",
        "rewind here",
        true,
        pal,
    ) + 2;
    button(buf, bx, inner.bottom().saturating_sub(1), "esc", "cancel", false, pal);
}
