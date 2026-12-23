//! The loader gallery.

use ez_motion::ALL;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Depth, Pane, put_right, render_motion_frame};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// Renders the Loader gallery previewing registered `ez-motion` animations.
pub fn draw_loaders(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(
        buf,
        area,
        &[("↑↓", "move", "key:move"), ("esc", "back", "key:back")],
        state,
        pal,
    );
    let count = format!("{} loaders", ALL.len());
    let inner = Pane::new(Hue::Cyan, &[("loaders", pal.ink_bold())])
        .right(&[(&count, pal.dim())])
        .draw(buf, Rect::new(area.x, area.y + 1, area.width, area.height - 2), pal);
    let tw = 34_u16;
    let th = 14_u16;
    let cols = (inner.width / tw).max(1);
    let rows = (inner.height / th).max(1);
    for (idx, loader) in ALL.iter().take(usize::from(cols * rows)).enumerate() {
        let col = (idx as u16) % cols;
        let row = (idx as u16) / cols;
        let x = inner.x + col * tw;
        let y = inner.y + row * th;
        let sel = idx == (state.selected % ALL.len());
        let title = [(loader.label, if sel { pal.acc_bold() } else { pal.ink() })];
        let (hue, depth) = if sel {
            (Hue::Acc, Depth::Alive)
        } else {
            (Hue::Cyan, Depth::Flat)
        };
        let place = Rect::new(x, y, tw.saturating_sub(1), th.saturating_sub(1));
        let tile = Pane::new(hue, &title).depth(depth).draw(buf, place, pal);
        let frame = (loader.frame)(state.tick_ms, tile.width.min(30), tile.height.min(11));
        render_motion_frame(buf, tile.x, tile.y, &frame, pal);
        put_right(
            buf,
            tile.right(),
            tile.bottom().saturating_sub(1),
            &[(loader.id, pal.dim())],
        );
    }
}
