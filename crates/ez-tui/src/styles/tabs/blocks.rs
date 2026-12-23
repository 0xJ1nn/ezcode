//! Blocks tab style: the open tab is lit, the rest are quiet.

use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{put_str, tint_rect};
use crate::styles::DrawCtx;
use crate::styles::tabs::{Tab, TabEdge, TabLook};

/// Blocks tabs style.
pub struct Blocks;

impl TabLook for Blocks {
    fn rows(&self) -> u16 {
        1
    }

    fn edge(&self) -> TabEdge {
        TabEdge::Rule
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + if tab.cur { 6 } else { 4 }
    }

    fn close(&self, tab: &Tab) -> Option<u16> {
        tab.cur.then_some(tab.len + 4)
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        let bg = if tab.cur { pal.s3 } else { pal.s1 };
        tint_rect(ctx.buf, Rect::new(tab.x, tab.y, self.size(tab), 1), bg);
        put_char(
            ctx,
            tab.x + 1,
            tab.y,
            tab.mark,
            pal.fg(pal.hue_color(tab.mark_hue)).bg(bg),
        );
        let text_style = if tab.cur { pal.ink_bold() } else { pal.dim() }.bg(bg);
        let end = put(ctx, tab.x + 3, tab.y, &tab.text, text_style);
        if tab.cur {
            put(ctx, end + 1, tab.y, "×", pal.dim().bg(bg));
        }
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}

fn put_char(ctx: &mut DrawCtx, x: u16, y: u16, ch: char, style: Style) {
    let mut buf = [0u8; 4];
    put(ctx, x, y, ch.encode_utf8(&mut buf), style);
}
