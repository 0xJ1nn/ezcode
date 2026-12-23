//! The menu over the mode control: what the session may do.

use ratatui::layout::Rect;

use crate::kit::{Depth, Pane, lit_row, pad, put_segs};
use crate::modes::{MODES, index_of};
use crate::store::AppState;
use crate::styles::DrawCtx;
use crate::theme::Hue;

/// Draws the menu just above the control it belongs to, wherever the bar style put it.
pub(super) fn draw(ctx: &mut DrawCtx, state: &mut AppState, area: Rect) {
    let Some(picked) = state.mode_menu else {
        return;
    };
    let corner = Rect::new(area.x + 1, area.bottom().saturating_sub(1), 1, 1);
    let mode_hit = state.hits.iter().rev().find(|hit| hit.target == "bar:mode");
    let control = mode_hit.map_or(corner, |hit| hit.rect);
    let pal = ctx.pal;
    let width = 64.min(area.width.saturating_sub(4));
    let height = MODES.len() as u16 + 2;
    let x = control.x.min(area.right().saturating_sub(width + 1));
    let y = control.y.saturating_sub(height).max(area.y);
    let frame = Rect::new(x, y, width, height);
    let title = [("what it may do", pal.ink_bold())];
    let inner = Pane::new(Hue::Vio, &title)
        .depth(Depth::Raised)
        .draw(ctx.buf, frame, pal);
    let current = index_of(state.view.mode);
    for (index, (entry, y)) in MODES.iter().zip(inner.y..).enumerate() {
        let row = Rect::new(x + 1, y, width.saturating_sub(2), 1);
        if index == picked {
            lit_row(ctx.buf, row, pal);
        }
        let on = index == current;
        let segs = [
            (
                if on { "● " } else { "○ " }.to_owned(),
                pal.fg(pal.hue_color(entry.hue)),
            ),
            (pad(entry.name, 15), if on { pal.ink_bold() } else { pal.text() }),
            (entry.note.to_owned(), pal.dim()),
        ];
        put_segs(ctx.buf, x + 2, y, width.saturating_sub(4), &segs);
        state.add_hit(row, format!("mode:{index}"));
    }
}
