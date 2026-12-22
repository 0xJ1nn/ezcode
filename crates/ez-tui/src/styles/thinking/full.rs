//! Full text thinking style: all of it, in grey italic.

use crate::kit::{Block, wrap_segs};
use crate::styles::DrawCtx;
use crate::styles::thinking::{ThinkingStyle, ThinkingView, folded_line, thought_style};

/// Full text thinking style.
pub struct Full;

impl ThinkingStyle for Full {
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut out = vec![folded_line(view, width, ctx, pal)];
        for line in wrap_segs(
            &[(view.text.clone(), thought_style(pal))],
            usize::from(width).saturating_sub(2),
            2,
            pal,
        ) {
            out.push(crate::kit::plain(line));
        }
        out
    }

    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        vec![folded_line(view, width, ctx, ctx.pal)]
    }
}
