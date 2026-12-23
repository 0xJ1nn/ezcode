//! Boxes tab style: the most visible tabs, three rows tall.

use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{fill, frame, put_str};
use crate::styles::DrawCtx;
use crate::styles::tabs::{Tab, TabEdge, TabLook};

/// Boxes tabs style.
pub struct Boxes;

impl TabLook for Boxes {
    fn rows(&self) -> u16 {
        3
    }

    fn edge(&self) -> TabEdge {
        TabEdge::Rule
    }

    fn gap(&self) -> u16 {
        0
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + if tab.cur { 7 } else { 5 }
    }

    fn close(&self, tab: &Tab) -> Option<u16> {
        tab.cur.then_some(tab.len + 4)
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        let edge = if tab.cur { pal.acc() } else { pal.rule() };
        let width = self.size(tab);
        let area = Rect::new(tab.x, tab.y, width, 3);
        fill(ctx.buf, area, pal.canvas());
        frame(ctx.buf, area, edge);
        let mark_style = pal.fg(pal.hue_color(tab.mark_hue));
        let mut glyph = [0u8; 4];
        put(ctx, tab.x + 1, tab.y + 1, tab.mark.encode_utf8(&mut glyph), mark_style);
        let text_style = if tab.cur { pal.ink_bold() } else { pal.dim() };
        let end = put(ctx, tab.x + 3, tab.y + 1, &tab.text, text_style);
        if tab.cur {
            put(ctx, end + 1, tab.y + 1, "×", pal.dim());
        }
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}
