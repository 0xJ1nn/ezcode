//! Underline tab style: a line under the open tab.

use ez_core::Motion;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Beam, Travel, put_str, wash};
use crate::styles::DrawCtx;
use crate::styles::tabs::{Doing, Tab, TabEdge, TabLook};
use crate::theme::Hue;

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
        // The open tab stands in its own light, with a cell of it on each side.
        let lit = Rect::new(tab.x.saturating_sub(1), tab.y, self.size(tab) + 2, 1);
        if tab.cur {
            wash(ctx.buf, lit, (Hue::Acc, 0.34), (Hue::Vio, 0.2), pal);
        } else if tab.doing == Doing::NeedsYou {
            wash(ctx.buf, lit, (Hue::Acc, 0.16), (Hue::Acc, 0.16), pal);
        }
        put_char(ctx, tab.x, tab.y, tab.mark, pal.fg(pal.hue_color(tab.mark_hue)));
        let text = match tab.doing {
            _ if tab.cur => pal.ink_bold(),
            Doing::NeedsYou if pal.is_lit() => pal.acc(),
            Doing::Works | Doing::Done if pal.is_lit() => pal.text(),
            _ => pal.dim(),
        };
        let end = put(ctx, tab.x + 2, tab.y, &tab.text, text);
        if tab.cur {
            put(ctx, end + 1, tab.y, "×", pal.dim());
        }
        if pal.is_lit() {
            line(ctx, lit, tab);
        } else if tab.cur {
            let rule = "━".repeat(usize::from(tab.len + 4));
            put(ctx, tab.x, tab.y + 1, &rule, pal.acc());
        }
    }
}

/// The line under a tab: a run of light under the open one, a thin line in the colour of what another one does.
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
            k: 1.0,
            sign: '━',
            travel: travel(28),
        }
    } else {
        Beam {
            hues: &[hue],
            k: 0.55,
            sign: '─',
            travel: travel(60),
        }
    };
    beam.draw_over(ctx.buf, lit.x, lit.y + 1, lit.width, "─", ctx.pal);
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}

fn put_char(ctx: &mut DrawCtx, x: u16, y: u16, ch: char, style: Style) {
    let mut buf = [0u8; 4];
    put(ctx, x, y, ch.encode_utf8(&mut buf), style);
}
