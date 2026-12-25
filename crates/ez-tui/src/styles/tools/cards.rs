//! Cards tool style: filled blocks without lines.

use ratatui::style::Modifier;

use super::paint::{arg_room, counts, fit_line, mark_char, result_segs, styled, surface_color};
use crate::kit::{Block, Line, clip, lr};
use crate::styles::DrawCtx;
use crate::styles::tools::{ToolLook, ToolView};

/// Cards tool style.
pub struct Cards;

impl ToolLook for Cards {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let hue_style = pal.fg(pal.hue_color(view.hue)).add_modifier(Modifier::BOLD);
        let mark = mark_char(view, ctx, false).to_string();
        let arg_limit = arg_room(view, width, pal, view.verb.chars().count() + 4);
        let mut left = vec![
            (format!("{mark} "), hue_style),
            (view.verb.clone(), hue_style),
            (format!("  {}", clip(&view.arg, arg_limit)), pal.ink()),
        ];
        left.extend(counts(view, pal));
        let head = lr(left, result_segs(view, pal), usize::from(width.saturating_sub(2)), pal);
        let mut out = vec![Block::Line(Line {
            segs: head,
            bg: Some(pal.tint(view.hue).into()),
            pad: 1,
            from: 0,
        })];
        let room = usize::from(width.saturating_sub(6));
        for line in &view.lines {
            out.push(Block::Line(Line {
                segs: fit_line(styled(line, view.hue, pal), room, pal),
                bg: surface_color(line.bg, pal).or(Some(pal.faint(view.hue).into())),
                pad: 3,
                from: 0,
            }));
        }
        out
    }
}
