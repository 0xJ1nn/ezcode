//! Underline tab style: a line under the open tab.

use ratatui::style::Style;

use crate::kit::put_str;
use crate::styles::DrawCtx;
use crate::styles::tabs::{Tab, TabEdge, TabLook};

/// Underline tabs style.
pub struct Underline;

impl TabLook for Underline {
    fn rows(&self) -> u16 {
        1
    }

    fn edge(&self) -> TabEdge {
        TabEdge::Rule
    }

    fn gap(&self) -> u16 {
        3
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + if tab.cur { 4 } else { 2 }
    }

    fn close(&self, tab: &Tab) -> Option<u16> {
        tab.cur.then_some(tab.len + 3)
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        put_char(ctx, tab.x, tab.y, tab.mark, pal.fg(pal.hue_color(tab.mark_hue)));
        let text_style = if tab.cur { pal.ink_bold() } else { pal.dim() };
        let end = put(ctx, tab.x + 2, tab.y, &tab.text, text_style);
        if tab.cur {
            put(ctx, end + 1, tab.y, "×", pal.line());
            let rule = "━".repeat(usize::from(tab.len + 4));
            put(ctx, tab.x, tab.y + 1, &rule, pal.acc());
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
