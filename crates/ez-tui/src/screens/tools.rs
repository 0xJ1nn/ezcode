//! Usage and Loader gallery screens.

use ez_motion::ALL;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Depth, Pane, put_center, put_right, put_str, render_motion_frame};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// Renders token, cache-hit, and cost usage metrics.
pub fn draw_usage(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(buf, area, &[("esc", "back", "key:back")], state, pal);
    let inner = Pane::new(Hue::Ok, &[("usage", pal.ink_bold())])
        .right(&[("session", pal.ink_bold())])
        .draw(buf, Rect::new(area.x, area.y + 1, area.width, area.height - 2), pal);
    let total_in = state.view.usage.input_tokens;
    let total_out = state.view.usage.output_tokens;
    let cache = state.view.usage.cache_read_tokens;
    let denom = total_in.saturating_add(cache);
    let hit_pct = if denom == 0 {
        0.0
    } else {
        (cache as f64 / denom as f64) * 100.0
    };
    if denom == 0 && total_out == 0 {
        put_center(
            buf,
            inner.x,
            inner.width,
            inner.y + inner.height / 2,
            &[("No usage yet.", pal.ink())],
        );
        return;
    }
    let rows = [
        ("input tokens", format!("{total_in}")),
        ("output tokens", format!("{total_out}")),
        ("cache read", format!("{cache} ({hit_pct:.1}%)")),
        (
            "estimated cost",
            state
                .view
                .cost()
                .map_or_else(|| "price not known".to_owned(), |cost| format!("${cost:.4}")),
        ),
        (
            "model",
            format!("{}/{}", state.view.model.provider, state.view.model.id),
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = inner.y + 2 + idx as u16 * 2;
        put_str(buf, inner.x + 2, y, 20, k, pal.dim());
        put_str(buf, inner.x + 24, y, inner.width.saturating_sub(26), v, pal.ink_bold());
    }
}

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
