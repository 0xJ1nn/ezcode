//! Labels bar style: a small label over each value.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::put_str;
use crate::styles::DrawCtx;
use crate::styles::bar::words::words_rects;
use crate::styles::bar::{BarLook, Dial, draw_words_at};

/// Labels bar style.
pub struct Labels;

impl BarLook for Labels {
    fn rows(&self, width: u16) -> u16 {
        if width >= 72 { 2 } else { 1 }
    }

    fn draw(&self, ctx: &mut DrawCtx, mut x: u16, y: u16, dials: &[Dial]) -> u16 {
        if self.rows(ctx.width) == 1 {
            return draw_words_at(ctx, x, y, dials, "  ·  ");
        }
        let pal = ctx.pal;
        for dial in dials {
            put(ctx, x + 1, y - 1, dial.id, pal.line());
            let style = match dial.hue {
                Some(hue) => pal
                    .fg(pal.hue_color(hue))
                    .bg(pal.tint(hue))
                    .add_modifier(Modifier::BOLD),
                None => pal.ink(),
            };
            put(ctx, x + 1, y, &dial.label, style);
            let width = dial.label.chars().count().max(dial.id.chars().count()) as u16;
            x += width + 4;
        }
        x
    }

    fn dial_rects(&self, x: u16, y: u16, dials: &[Dial], width: u16) -> Vec<(Rect, &'static str)> {
        if self.rows(width) == 1 {
            return words_rects(x, y, dials);
        }
        let mut rects = Vec::new();
        let mut cx = x;
        for dial in dials {
            let w = dial.label.chars().count().max(dial.id.chars().count()) as u16 + 4;
            rects.push((Rect::new(cx, y - 1, w, 2), dial.id));
            cx += w;
        }
        rects
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}
