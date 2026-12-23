//! Framed thinking style: in a frame of its own.

use crate::kit::{Block, FrameBlock, FrameRow, wrap_segs};
use crate::styles::DrawCtx;
use crate::styles::thinking::{ThinkingLook, ThinkingView, folded_line, label, thought_style};

/// Framed thinking style.
pub struct Framed;

impl ThinkingLook for Framed {
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let rows = wrap_segs(
            &[(
                view.text.clone(),
                thought_style(pal).add_modifier(ratatui::style::Modifier::ITALIC),
            )],
            usize::from(width).saturating_sub(4),
            0,
            pal,
        )
        .into_iter()
        .map(|segs| FrameRow { segs, bg: None })
        .collect();
        let right = match &view.d {
            Some(d) => vec![(d.clone(), pal.line())],
            None => Vec::new(),
        };
        vec![Block::Frame(FrameBlock {
            edge: pal.edge(crate::theme::Hue::Vio),
            fill: Some(pal.faint(crate::theme::Hue::Vio).into()),
            title: label(view, ctx, pal),
            right,
            rows,
            sweep: view.run.then(|| pal.hue_color(crate::theme::Hue::Vio)),
        })]
    }

    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        vec![folded_line(view, width, ctx, ctx.pal)]
    }
}
