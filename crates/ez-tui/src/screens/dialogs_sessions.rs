//! Sessions manager (`^s`).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::input::actions::filtered_sessions;
use crate::kit::{put_center, put_segs, rounded_box};
use crate::screens::header::{draw_header, draw_keys};
use crate::screens::session_rows::{Detail, draw_row};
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
    let detail = if area.width < 100 {
        Detail::Folder
    } else {
        Detail::Turns
    };
    state.selected = state.selected.min(list.len() - 1);
    let view = usize::from(inner.height.saturating_sub(5)).max(1);
    let first = state.selected.saturating_sub(view - 1);
    for (row, (idx, saved)) in (0_u16..).zip(list.iter().enumerate().skip(first).take(view)) {
        let rect = Rect::new(inner.x + 1, inner.y + 3 + row, inner.width.saturating_sub(2), 1);
        draw_row(buf, rect, state, saved, detail, idx == state.selected, pal);
        state.add_hit(rect, format!("home:session:{}", saved.id));
    }
}
