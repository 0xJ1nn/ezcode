//! Badges tool style: the step is a coloured badge.

use ratatui::style::Modifier;

use crate::kit::tool_paint::{counts, mark_char, result_segs, styled, surface_color};
use crate::kit::{Block, Line, clip, lr};
use crate::styles::DrawCtx;
use crate::styles::tools::{ToolStyle, ToolView};

/// Badges tool style.
pub struct Badges;

impl ToolStyle for Badges {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let badge_style = pal
            .fg(pal.hue_color(view.hue))
            .bg(pal.tint(view.hue))
            .add_modifier(Modifier::BOLD);
        let mark = mark_char(view, ctx, false).to_string();
        let arg_limit = usize::from(width.saturating_sub(30)).max(8);
        let mut left = vec![
            (format!(" {} ", view.verb), badge_style),
            (format!("  {}", clip(&view.arg, arg_limit)), pal.ink()),
        ];
        left.extend(counts(view, pal));
        let mut right = result_segs(view, pal);
        right.push((format!(" {mark}"), pal.fg(pal.hue_color(view.hue))));
        let head = lr(left, right, usize::from(width), pal);
        let mut out = vec![Block::Line(Line {
            segs: head,
            bg: None,
            pad: 0,
            from: 0,
        })];
        for line in &view.lines {
            out.push(Block::Line(Line {
                segs: styled(line, view.hue, pal),
                bg: surface_color(line.bg, pal).or(Some(pal.s1)),
                pad: 2,
                from: 0,
            }));
        }
        out
    }
}
