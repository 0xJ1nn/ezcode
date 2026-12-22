//! The menu over the mode control: what the session may do.

use ratatui::layout::Rect;

use crate::kit::{fill, pad, put_segs, rounded_box, tint_rect};
use crate::modes::{MODES, index_of};
use crate::store::AppState;
use crate::styles::DrawCtx;

/// Draws the menu above the bar, starting at the control it belongs to.
pub(super) fn draw(ctx: &mut DrawCtx, state: &mut AppState, area: Rect, control_x: u16, bar_rows: u16) {
    let Some(picked) = state.mode_menu else {
        return;
    };
    let pal = ctx.pal;
    let width = 64.min(area.width.saturating_sub(4));
    let height = MODES.len() as u16 + 2;
    let x = control_x.min(area.right().saturating_sub(width + 1));
    let y = area.bottom().saturating_sub(bar_rows + 1 + height);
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
