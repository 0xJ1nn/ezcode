//! Home.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::screens::header::draw_header;
use crate::store::AppState;
use crate::styles::{DrawCtx, bar};
use crate::theme::Palette;

/// Renders the Home launcher screen with the scene of this run, prompt, and sessions list.
pub fn draw_home(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    crate::screens::home_column::draw_home_column(buf, area, state, pal, true);
    let mut ctx = DrawCtx {
        buf,
        pal,
        width: area.width,
        tick_ms: state.tick_ms,
        motion: state.motion,
    };
    bar::draw(&mut ctx, state, area);
}
