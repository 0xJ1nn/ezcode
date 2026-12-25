//! Plain words bar style: quietest, words and dots.

use ratatui::layout::Rect;

use crate::prompt::wrap::cells;
use crate::styles::DrawCtx;
use crate::styles::bar::{BarLook, Dial, draw_words_at};

/// Plain words bar style.
pub struct Words;

impl BarLook for Words {
    fn rows(&self, _width: u16) -> u16 {
        1
    }

    fn draw(&self, ctx: &mut DrawCtx, x: u16, y: u16, dials: &[Dial]) -> u16 {
        draw_words_at(ctx, x, y, dials, "  ·  ")
    }

    fn dial_rects(&self, x: u16, y: u16, dials: &[Dial], _width: u16) -> Vec<(Rect, &'static str)> {
        words_rects(x, y, dials)
    }
}

pub(super) fn words_rects(mut x: u16, y: u16, dials: &[Dial]) -> Vec<(Rect, &'static str)> {
    let mut rects = Vec::new();
    for (index, dial) in dials.iter().enumerate() {
        if index > 0 {
            x += 5;
        }
        let width = cells(&dial.label) as u16;
        rects.push((Rect::new(x, y, width, 1), dial.id));
        x += width;
    }
    rects
}
