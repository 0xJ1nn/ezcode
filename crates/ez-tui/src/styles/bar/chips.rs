//! Chips bar style: each control is a small button.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::put_str;
use crate::prompt::wrap::cells;
use crate::styles::DrawCtx;
use crate::styles::bar::{BarLook, Dial};
use crate::theme::{Hue, Palette};

/// Chips bar style.
pub struct Chips;

impl BarLook for Chips {
    fn rows(&self, _width: u16) -> u16 {
        1
    }

    fn draw(&self, ctx: &mut DrawCtx, mut x: u16, y: u16, dials: &[Dial]) -> u16 {
        let pal = ctx.pal;
        for dial in dials {
            let (body, side) = styles(dial, pal);
            x = put(ctx, x, y, " ", side);
            x = put(ctx, x, y, &dial.label, body);
            x = put(ctx, x, y, " ▾ ", side) + 1;
        }
        x
    }

    fn dial_rects(&self, mut x: u16, y: u16, dials: &[Dial], _width: u16) -> Vec<(Rect, &'static str)> {
        let mut rects = Vec::new();
        for dial in dials {
            let width = cells(&dial.label) as u16 + 5;
            rects.push((Rect::new(x, y, width, 1), dial.id));
            x += width;
        }
        rects
    }
}

fn styles(dial: &Dial, pal: Palette) -> (Style, Style) {
    if pal.is_lit() {
        // The mode says how much ez may do, so its light is the strongest.
        let (hue, k) = dial.hue.map_or((Hue::Cyan, 0.22), |hue| (hue, 0.4));
        let (color, bg) = (pal.hue_color(hue), pal.glow(hue, k));
        let word = if dial.hue.is_some() { color } else { pal.ink };
        return (pal.fg(word).bg(bg).add_modifier(Modifier::BOLD), pal.fg(color).bg(bg));
    }
    match dial.hue {
        Some(hue) => {
            let color = pal.hue_color(hue);
            let bg = pal.tint(hue);
            (pal.fg(color).bg(bg).add_modifier(Modifier::BOLD), pal.fg(color).bg(bg))
        }
        None => (pal.ink().bg(pal.s2), pal.dim().bg(pal.s2)),
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}
