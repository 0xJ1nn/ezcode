//! Numbers tab style: numbered tabs, like tmux.

use ratatui::style::{Modifier, Style};

use crate::kit::put_str;
use crate::styles::DrawCtx;
use crate::styles::tabs::{Tab, TabEdge, TabStyle};

/// Numbers tabs style.
pub struct Numbers;

impl TabStyle for Numbers {
    fn rows(&self) -> u16 {
        1
    }

    fn edge(&self) -> TabEdge {
        TabEdge::Rule
    }

    fn size(&self, tab: &Tab) -> u16 {
        tab.len + 6
    }

    fn draw(&self, ctx: &mut DrawCtx, tab: &Tab) {
        let pal = ctx.pal;
        let label = format!(" {} {} ", tab.n, tab.text);
        let body = if tab.cur {
            Style::new().fg(pal.bg).bg(pal.ink).add_modifier(Modifier::BOLD)
        } else {
            pal.dim().bg(pal.s1)
        };
        let end = put(ctx, tab.x, tab.y, &label, body);
        let mut mark = String::new();
        mark.push(tab.mark);
        mark.push(' ');
        put(
            ctx,
            end,
            tab.y,
            &mark,
            pal.fg(pal.hue_color(tab.mark_hue)).bg(pal.s1),
        );
    }
}

fn put(ctx: &mut DrawCtx, x: u16, y: u16, text: &str, style: Style) -> u16 {
    put_str(ctx.buf, x, y, ctx.width, text, style)
}
