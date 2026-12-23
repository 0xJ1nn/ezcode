//! Folder tab style: the open tab joins its pane.

use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{put_str, tint_rect};
use crate::styles::DrawCtx;
use crate::styles::tabs::{Tab, TabEdge, TabLook};

/// Folder tabs style.
pub struct Folder;

impl TabLook for Folder {
    fn rows(&self) -> u16 {
        1
    }

    fn edge(&self) -> TabEdge {
        TabEdge::Line
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + if tab.cur { 8 } else { 4 }
    }

    fn close(&self, tab: &Tab) -> Option<u16> {
        tab.cur.then_some(tab.len + 5)
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        if !tab.cur {
            tint_rect(ctx.buf, Rect::new(tab.x, tab.y, self.size(tab), 1), pal.s1);
            put_char(ctx, tab.x + 1, tab.y, tab.mark, pal.fg(pal.hue_color(tab.mark_hue)));
            put(ctx, tab.x + 3, tab.y, &tab.text, pal.dim());
            return;
        }
        let end = tab.x + tab.len + 7;
        put(ctx, tab.x, tab.y, "╭", pal.line());
        put(ctx, end, tab.y, "╮", pal.line());
        let row = format!("╯{}╰", " ".repeat(usize::from(end - tab.x - 1)));
        put(ctx, tab.x, tab.y + 1, &row, pal.line());
        put_char(ctx, tab.x + 2, tab.y, tab.mark, pal.fg(pal.hue_color(tab.mark_hue)));
        put(ctx, tab.x + 4, tab.y, &tab.text, pal.ink_bold());
        put(ctx, end - 2, tab.y, "×", pal.dim());
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}

fn put_char(ctx: &mut DrawCtx, x: u16, y: u16, ch: char, style: Style) {
    let mut buf = [0u8; 4];
    put(ctx, x, y, ch.encode_utf8(&mut buf), style);
}
