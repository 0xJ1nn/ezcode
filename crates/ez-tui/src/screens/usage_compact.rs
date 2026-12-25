//! The Usage screen laid out as a tall stack that scrolls in narrow or short windows.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{ScrollMetrics, fill, scrollbar};
use crate::screens::scroll_page;
use crate::screens::usage::{Turn, draw_kinds, draw_list, draw_model, draw_tile_grid, draw_turns};
use crate::store::AppState;
use crate::theme::Palette;

const TILES_H: u16 = 10;
const KINDS_H: u16 = 12;
const TURNS_H: u16 = 10;
const MODEL_H: u16 = 11;

/// Draws all four tiles and every section under each other, clipped to the scroll viewport.
pub(super) fn draw(buf: &mut Buffer, page: Rect, state: &mut AppState, turns: &[Turn], pal: Palette) {
    let list_h = (turns.len().max(1) as u16 + 2).max(5);
    let total = usize::from(TILES_H + KINDS_H + TURNS_H + list_h + MODEL_H);
    let vp = scroll_page::begin(state, page, total);
    if vp.view == 0 {
        return;
    }
    let height = total.max(vp.view) as u16;
    let mut virtual_page = Buffer::empty(Rect::new(0, 0, page.width, height));
    fill(&mut virtual_page, Rect::new(0, 0, page.width, height), pal.canvas());
    let mut y = 0u16;
    draw_tile_grid(
        &mut virtual_page,
        Rect::new(0, y, page.width, TILES_H),
        state,
        turns,
        pal,
    );
    y += TILES_H;
    draw_kinds(
        &mut virtual_page,
        Rect::new(0, y, page.width, KINDS_H),
        state.view.usage,
        pal,
    );
    y += KINDS_H;
    draw_turns(
        &mut virtual_page,
        Rect::new(0, y, page.width, TURNS_H),
        turns,
        state.view.is_busy() || state.view.turn_active,
        pal,
    );
    y += TURNS_H;
    draw_list(&mut virtual_page, Rect::new(0, y, page.width, list_h), turns, pal);
    y += list_h;
    draw_model(&mut virtual_page, Rect::new(0, y, page.width, MODEL_H), state, pal);
    scroll_page::copy_rows(buf, page, &virtual_page, vp);
    let metrics = ScrollMetrics {
        total,
        view: vp.view,
        off: vp.off,
    };
    scrollbar(
        buf,
        page.right().saturating_sub(1),
        page.y + 1,
        vp.view.saturating_sub(2) as u16,
        metrics,
        pal,
    );
    scroll_page::draw_footer(buf, page, vp, total, pal);
}
