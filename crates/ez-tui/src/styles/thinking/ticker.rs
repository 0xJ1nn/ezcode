//! Ticker thinking style: one line that keeps moving.

use crate::kit::{Block, clip, lr, plain};
use crate::styles::DrawCtx;
use crate::styles::thinking::{ThinkingLook, ThinkingView, label, thought_style, time};

/// Ticker thinking style.
pub struct Ticker;

impl ThinkingLook for Ticker {
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let chars: Vec<char> = view.text.chars().collect();
        let room = usize::from(width.saturating_sub(22));
        let k = if view.run && ctx.motion == ez_protocol::Motion::Full {
            let len = chars.len();
            (room + ((ctx.tick_ms / 45) as usize) % (len + 20)).min(len)
        } else {
            chars.len()
        };
        let shown = if k > room && k >= 2 {
            let mut text = "…".to_owned();
            text.extend(&chars[k - room + 1..k]);
            text
        } else {
            chars[..k].iter().collect()
        };
        let mut left = label(view, ctx, pal);
        left.push(("  ".to_owned(), pal.text()));
        left.push((shown, thought_style(pal)));
        vec![plain(lr(left, time(view, pal), usize::from(width), pal))]
    }

    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block> {
        let pal = ctx.pal;
        let mut left = label(view, ctx, pal);
        left.push((
            format!("  {}", clip(&view.text, usize::from(width.saturating_sub(22)))),
            thought_style(pal),
        ));
        vec![plain(lr(left, time(view, pal), usize::from(width), pal))]
    }
}
