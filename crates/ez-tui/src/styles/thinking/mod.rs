//! Thinking styles: one plain view struct and one trait for every style.

pub mod compact;
pub mod fading;
pub mod framed;
pub mod full;
pub mod hidden;
pub mod ticker;

use ez_protocol::ThinkingStyle;
use ratatui::style::{Modifier, Style};

use crate::kit::{Block, Segs, fmt_duration, lr, shim, spin_glyph};
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, StyleEntry, Styles};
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
pub trait ThinkingLook: Sync {
    /// Draws the expanded or running form.
    fn run(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
    /// Draws the single folded line.
    fn folded(&self, view: &ThinkingView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
}

/// Every thinking style. A new one is a file in this folder and a row here.
pub static STYLES: Styles<ThinkingStyle, dyn ThinkingLook> = Styles {
    name: "thinking",
    all: &[
        StyleEntry {
            choice: ThinkingStyle::Hidden,
            name: "Hidden",
            note: "Do not show thinking in the transcript",
            look: &hidden::Hidden,
        },
        StyleEntry {
            choice: ThinkingStyle::Compact,
            name: "Collapsed",
            note: "One quiet line until expanded",
            look: &compact::Compact,
        },
        StyleEntry {
            choice: ThinkingStyle::Full,
            name: "Full (verbose)",
            note: "All of it, in grey italic, staying expanded",
            look: &full::Full,
        },
        StyleEntry {
            choice: ThinkingStyle::Ticker,
            name: "Ticker",
            note: "One line that keeps moving",
            look: &ticker::Ticker,
        },
        StyleEntry {
            choice: ThinkingStyle::Framed,
            name: "Framed",
            note: "In a frame of its own",
            look: &framed::Framed,
        },
        StyleEntry {
            choice: ThinkingStyle::Fading,
            name: "Fading lines",
            note: "Only the last three lines while thinking",
            look: &fading::Fading,
        },
    ],
    get: |choices| choices.thinking,
    set: |choices, choice| choices.thinking = choice,
};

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
    let choice = state.styles.thinking;
    let open = *open || choice == ThinkingStyle::Full || (state.is_verbose() && choice != ThinkingStyle::Hidden);
    let view = ThinkingView {
        text: text.replace('\n', " "),
        d: Some(end.saturating_sub(*started_ms))
            .filter(|ms| *ms > 0)
            .map(fmt_duration),
        run: ended_ms.is_none(),
        open,
    };
    let style = STYLES.look(&state.styles);
    Some(if view.run || view.open {
        style.run(&view, width, ctx)
    } else {
        style.folded(&view, width, ctx)
    })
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
