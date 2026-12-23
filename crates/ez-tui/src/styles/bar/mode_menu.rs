//! The menu over the mode control: what the session may do.

use ratatui::layout::Rect;

use crate::kit::{fill, pad, put_segs, rounded_box, tint_rect};
use crate::modes::{MODES, index_of};
use crate::store::AppState;
use crate::styles::DrawCtx;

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
    fill(ctx.buf, frame, pal.text().bg(pal.s1));
    let title = [("what it may do", pal.ink_bold())];
    let inner = rounded_box(ctx.buf, frame, pal.ink(), pal.text().bg(pal.s1), &title, &[]);
    let current = index_of(state.view.mode);
    for (index, (entry, y)) in MODES.iter().zip(inner.y..).enumerate() {
        let row = Rect::new(x + 1, y, width - 2, 1);
        if index == picked {
            tint_rect(ctx.buf, row, pal.s3);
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
        let surface = if index == picked { pal.s3 } else { pal.s1 };
        let segs = segs.map(|(text, style)| (text, style.bg(surface)));
        put_segs(ctx.buf, x + 2, y, width.saturating_sub(4), &segs);
        state.add_hit(row, format!("mode:{index}"));
    }
}
