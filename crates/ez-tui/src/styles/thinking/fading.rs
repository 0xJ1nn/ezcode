//! Fading thinking style: only the last three lines, older ones fade.

use crate::kit::{Block, Segs, wrap_segs};
use crate::styles::DrawCtx;
use crate::styles::thinking::{ThinkingStyle, ThinkingView, folded_line};
use crate::theme::Palette;

/// Fading thinking style.
pub struct Fading;

impl ThinkingStyle for Fading {
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let all = wrap_segs(
            &[(view.text.clone(), pal.dim())],
            usize::from(width).saturating_sub(2),
            2,
            pal,
        );
        if !view.run {
            let mut out = vec![folded_line(view, width, ctx, pal)];
            for line in all {
                out.push(crate::kit::plain(line));
            }
            return out;
        }
        let mut out = vec![folded_line(view, width, ctx, pal)];
        let last: Vec<Segs> = all.into_iter().rev().take(3).rev().collect();
        let tones = fade_tones(last.len(), pal);
        for (line, style) in last.into_iter().zip(tones) {
            out.push(crate::kit::plain(restyle(line, style)));
        }
        out
    }

    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        vec![folded_line(view, width, ctx, ctx.pal)]
    }
}

fn fade_tones(count: usize, pal: Palette) -> Vec<ratatui::style::Style> {
    let start = 3usize.saturating_sub(count);
    (start..3)
        .map(|index| match index {
            0 => pal.rule(),
            1 => pal.line(),
            _ => pal.text(),
        })
        .collect()
}

fn restyle(line: Segs, style: ratatui::style::Style) -> Segs {
    line.into_iter().map(|(text, _)| (text, style)).collect()
}
