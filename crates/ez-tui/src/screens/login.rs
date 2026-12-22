//! Adding a provider's key. It goes to the system's keychain and is never shown again.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{put_segs, put_str, rounded_box, select_row};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::Palette;

/// Draws the providers, and the key being written as dots.
pub fn draw_login(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [
        ("↑↓", "move", "key:move"),
        ("⏎", "add key", "key:addkey"),
        ("esc", "back", "key:back"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    let pane = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
    let inner = rounded_box(buf, pane, pal.line(), pal.ink(), &[("providers", pal.ink_bold())], &[]);
    let note = "Keys are stored in the OS keychain and never displayed again.";
    put_str(
        buf,
        inner.x + 2,
        inner.y + 1,
        inner.width.saturating_sub(4),
        note,
        pal.dim(),
    );
    let providers = state.providers();
    state.selected = state.selected.min(providers.len() - 1);
    let last = inner.bottom().saturating_sub(3);
    for ((index, (name, how)), y) in providers.iter().enumerate().zip(inner.y + 3..last) {
        let picked = index == state.selected;
        let on = |style: ratatui::style::Style| if picked { style.bg(pal.s2) } else { style };
        if picked {
            select_row(buf, inner.x + 1, y, inner.width.saturating_sub(1), pal);
        }
        put_str(
            buf,
            inner.x + 3,
            y,
            16,
            name,
            on(if picked { pal.ink_bold() } else { pal.ink() }),
        );
        put_str(buf, inner.x + 20, y, 30, how, on(pal.dim()));
        state.add_hit(
            Rect::new(inner.x + 1, y, inner.width - 1, 1),
            format!("login:row:{index}"),
        );
    }
    if state.login_editing {
        let dots = "•".repeat(state.login_input.chars().count());
        let label = format!("{} key: ", providers[state.selected].0);
        let row = [
            (label.as_str(), pal.ink_bold()),
            ("▕ ", pal.line()),
            (dots.as_str(), pal.ink()),
            ("▌ ▏", pal.acc()),
        ];
        put_segs(
            buf,
            inner.x + 2,
            inner.bottom().saturating_sub(2),
            inner.width.saturating_sub(4),
            &row,
        );
    }
}
