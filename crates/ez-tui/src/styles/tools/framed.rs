//! Framed tool style: a frame per step, in its colour.

use super::paint::{counts, frame_rows, link_segs, mark_char, result_segs, tone_style};
use crate::kit::{Block, FrameBlock, Segs, lr};
use crate::styles::DrawCtx;
use crate::styles::tools::{Tone, ToolLook, ToolView};
use crate::theme::Palette;

/// Framed tool style.
pub struct Framed;

impl ToolLook for Framed {
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let hue_style = pal.fg(pal.hue_color(view.hue));
        let mark = mark_char(view, ctx, false).to_string();
        let mut head: Segs = vec![(mark, hue_style)];
        head.push((format!(" {}", view.verb), pal.ink_bold()));
        head.push((format!("  {}", view.arg), arg_style(view, pal)));
        head.extend(counts(view, pal));
        let mut right = link_segs(view, pal, pal.acc().add_modifier(ratatui::style::Modifier::UNDERLINED));
        right.extend(result_segs(view, pal));
        if let Some(t) = &view.t {
            right.push((format!("  {t}"), pal.line()));
        }
        if view.lines.is_empty() {
            let lead = if view.foldable {
                ("▸ ".to_owned(), hue_style)
            } else {
                ("  ".to_owned(), hue_style)
            };
            let mut left = vec![lead];
            left.extend(head);
            return vec![Block::Line(crate::kit::Line {
                segs: lr(left, right, usize::from(width), pal),
                bg: None,
                pad: 0,
                from: 0,
            })];
        }
        vec![Block::Frame(FrameBlock {
            edge: pal.edge(view.hue),
            fill: Some(pal.faint(view.hue).into()),
            title: head,
            right,
            rows: frame_rows(view, width, pal),
            sweep: view.run.then(|| pal.hue_color(view.hue)),
        })]
    }
}

fn arg_style(view: &ToolView, pal: Palette) -> ratatui::style::Style {
    match view.arg_hue {
        Some(hue) => pal.fg(pal.hue_color(hue)),
        None => tone_style(Tone::Text, view.hue, pal),
    }
}
