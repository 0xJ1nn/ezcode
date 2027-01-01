//! Underline tab style: roomy soft-tinted pill tabs over a subtle hairline.

use ez_protocol::{Look, Motion};
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Beam, Travel, put_str, tint_rect, wash};
use crate::styles::DrawCtx;
use crate::styles::tabs::{Doing, Tab, TabLook};
use crate::theme::Hue;

/// Underline tabs style: roomy soft-tinted pill tabs over a subtle hairline.
pub struct Underline;

impl TabLook for Underline {
    fn rows(&self) -> u16 {
        1
    }

    fn touch(&self) -> u16 {
        2
    }

    fn joins_line(&self) -> bool {
        true
    }

    fn gap(&self) -> u16 {
        2
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + if tab.cur { 8 } else { 6 }
    }

    fn close(&self, tab: &Tab) -> Option<u16> {
        tab.cur.then_some(tab.len + 5)
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        let lit = Rect::new(tab.x, tab.y, self.size(tab), 1);
        if !tab.cur {
            if tab.doing == Doing::NeedsYou && pal.is_lit() {
                wash(ctx.buf, lit, (Hue::Acc, 0.16), (Hue::Acc, 0.16), pal);
            } else if pal.look != Look::Term16 {
                tint_rect(ctx.buf, lit, pal.s1);
            }
        }
        put_char(ctx, tab.x + 2, tab.y, tab.mark, pal.fg(pal.hue_color(tab.mark_hue)));
        let text = match tab.doing {
            _ if tab.cur => pal.ink_bold(),
            Doing::NeedsYou if pal.is_lit() => pal.acc(),
            Doing::Works | Doing::Done if pal.is_lit() => pal.text(),
            _ => pal.dim(),
        };
        let end = put(ctx, tab.x + 4, tab.y, &tab.text, text);
        if tab.cur {
            put(ctx, end + 1, tab.y, "×", pal.dim());
        }
        if pal.is_lit() && !tab.cur {
            line(ctx, lit, tab);
        }
    }

    fn light(&self, ctx: &mut DrawCtx, tab: &Tab, place: Rect) {
        let pal = ctx.pal;
        if pal.is_lit() {
            wash(ctx.buf, place, (Hue::Acc, 0.22), (Hue::Vio, 0.12), pal);
            line(ctx, place, tab);
        } else {
            if pal.look != Look::Term16 {
                tint_rect(ctx.buf, place, pal.s2);
            }
            let rule = "─".repeat(usize::from(place.width));
            put(ctx, place.x, place.y + 1, &rule, pal.acc());
        }
    }
}

/// Subtle hairline under the active pill, or a quiet hue hint for background activity.
fn line(ctx: &mut DrawCtx, lit: Rect, tab: &Tab) {
    let hue = match tab.doing {
        Doing::NeedsYou => Hue::Acc,
        Doing::Works | Doing::Done => Hue::Ok,
        Doing::Waits if tab.cur => Hue::Acc,
        Doing::Waits => return,
    };
    let moves = tab.doing == Doing::Works && ctx.motion == Motion::Full;
    let cells = usize::from(lit.width);
    let travel = |ms| {
        if moves {
            Travel::at(ctx.tick_ms, ms, cells)
        } else {
            Travel::STILL
        }
    };
    let beam = if tab.cur {
        Beam {
            hues: &[Hue::Acc, Hue::Vio],
            k: 0.72,
            sign: '─',
            travel: travel(36),
        }
    } else {
        Beam {
            hues: &[hue],
            k: 0.45,
            sign: '─',
            travel: travel(60),
        }
    };
    let ground = "─".repeat(cells);
    put(ctx, lit.x, lit.y + 1, &ground, ctx.pal.rule());
    beam.draw_over(ctx.buf, lit.x, lit.y + 1, lit.width, "─", ctx.pal);
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}

fn put_char(ctx: &mut DrawCtx, x: u16, y: u16, ch: char, style: Style) {
    let mut buf = [0u8; 4];
    put(ctx, x, y, ch.encode_utf8(&mut buf), style);
}
