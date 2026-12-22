//! Whole screens as text.

use ez_tui::screens::render;
use ez_tui::store::AppState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// The screen at a size, one string per row.
pub fn rows(state: &mut AppState, width: u16, height: u16) -> Vec<String> {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render(&mut buf, area, state);
    let cell = |x, y| buf.cell((x, y)).map_or(" ", |cell| cell.symbol());
    (0..height).map(|y| (0..width).map(|x| cell(x, y)).collect()).collect()
}
