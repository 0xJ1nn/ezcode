//! Thinking styles: one plain view struct and one trait for every style.

pub mod fading;
pub mod framed;
pub mod full;
pub mod ticker;

use ratatui::style::{Modifier, Style};

use crate::kit::{Block, Segs, lr, shim, spin_glyph};
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, thinking_style};
use crate::theme::Palette;

/// One thinking block as a style sees it.
#[derive(Debug, Clone)]
pub struct ThinkingView {
    /// Reasoning text joined into one line.
    pub text: String,
    /// Elapsed duration, when known.
    pub d: Option<String>,
    /// Whether the model is still thinking.
    pub run: bool,
    /// Whether the folded line is opened.
    pub open: bool,
}

/// Drawing contract for one thinking style.
pub trait ThinkingStyle: Sync {
    /// Draws the expanded or running form.
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
    /// Draws the single folded line.
    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
}

/// Builds a thinking view and draws it with the chosen style.
pub fn blocks_for(state: &AppState, item: &TranscriptItem, width: u16, ctx: &DrawCtx) -> Option<Vec<Block>> {
    let TranscriptItem::Thinking {
        text,
        started_ms,
        ended_ms,
        open,
        ..
    } = item
    else {
        return None;
    };
    let end = ended_ms.unwrap_or(ctx.tick_ms);
    let view = ThinkingView {
        text: text.replace('\n', " "),
        d: Some(fmt_duration(end.saturating_sub(*started_ms))),
        run: ended_ms.is_none(),
        open: *open,
    };
    let style = thinking_style(state.styles.thinking);
    Some(if view.run || view.open {
        style.run(&view, width, ctx)
    } else {
        style.folded(&view, width, ctx)
    })
}

fn fmt_duration(ms: u64) -> String {
    if ms < 10_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{}s", (ms as f64 / 1000.0).round() as u64)
    }
}

/// Label with spinner and shimmering word while running, or the fold marker when done.
pub(super) fn label(view: &ThinkingView, ctx: &DrawCtx, pal: Palette) -> Segs {
    let vio = pal.vio();
    if view.run {
        let mut out = vec![(format!("{} ", spin_glyph(ctx.motion, ctx.tick_ms)), vio)];
        out.extend(shim("Thinking", ctx.tick_ms, ctx.motion, vio, pal));
        out
    } else {
        vec![
            (if view.open { "▾ " } else { "▸ " }.to_owned(), vio),
            ("thought".to_owned(), vio),
        ]
    }
}

/// Duration aligned on the right.
pub(super) fn time(view: &ThinkingView, pal: Palette) -> Segs {
    match &view.d {
        Some(d) => vec![(format!("  {d}"), pal.line())],
        None => Vec::new(),
    }
}

/// Single folded line with the right-aligned duration.
pub(super) fn folded_line(view: &ThinkingView, width: u16, ctx: &DrawCtx, pal: Palette) -> Block {
    crate::kit::plain(lr(label(view, ctx, pal), time(view, pal), usize::from(width), pal))
}

/// Grey italic style for thought text.
pub(super) fn thought_style(pal: Palette) -> Style {
    pal.dim().add_modifier(Modifier::ITALIC)
}
