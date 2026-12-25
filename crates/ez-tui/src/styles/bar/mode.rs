//! Mode first bar style: the mode comes first and in colour.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::put_str;
use crate::prompt::wrap::cells;
use crate::styles::DrawCtx;
use crate::styles::bar::{BarLook, Dial};

/// Mode first bar style.
pub struct Mode;

impl BarLook for Mode {
    fn rows(&self, _width: u16) -> u16 {
        1
    }

    fn draw(&self, ctx: &mut DrawCtx, mut x: u16, y: u16, dials: &[Dial]) -> u16 {
        let pal = ctx.pal;
        for (index, dial) in sorted(dials).iter().enumerate() {
            let label = format!("  {}  ", dial.label);
            let style = match dial.hue {
                Some(hue) => pal
                    .fg(pal.hue_color(hue))
                    .bg(pal.tint(hue))
                    .add_modifier(Modifier::BOLD),
                None if index % 2 == 1 => pal.ink().bg(pal.s3),
                None => pal.ink().bg(pal.s2),
            };
            x = put(ctx, x, y, &label, style);
        }
        x
    }

    fn dial_rects(&self, mut x: u16, y: u16, dials: &[Dial], _width: u16) -> Vec<(Rect, &'static str)> {
        let mut rects = Vec::new();
        for dial in sorted(dials) {
            let width = cells(&dial.label) as u16 + 4;
            rects.push((Rect::new(x, y, width, 1), dial.id));
            x += width;
        }
        rects
    }
}

fn sorted(dials: &[Dial]) -> Vec<&Dial> {
    let mut out: Vec<&Dial> = dials.iter().filter(|dial| dial.hue.is_some()).collect();
    out.extend(dials.iter().filter(|dial| dial.hue.is_none()));
    out
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}
