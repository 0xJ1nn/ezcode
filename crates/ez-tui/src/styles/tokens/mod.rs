//! Token, time and cost lines: one view struct and one trait for every style.

pub mod bar;
pub mod chips;
pub mod ledger;
pub mod line;
pub mod trace;

use ez_protocol::{MemberState, PermissionMode, TokenUsage, TokensStyle};
use ratatui::style::{Modifier, Style};

use crate::kit::{Block, Segs, fmt_duration, fmt_short, shim, spin_glyph};
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, StyleEntry, Styles};
use crate::theme::{Hue, Palette};

/// One token line as a style sees it.
#[derive(Debug, Clone)]
pub struct TokenView {
    /// Phase word while a turn runs.
    pub word: String,
    /// Colour of the phase word.
    pub hue: Hue,
    /// Active mode name and hue, shown in the metadata strip.
    pub mode: Option<(String, Hue)>,
    /// Active model display name, shown in the metadata strip.
    pub model: Option<String>,
    /// Whether the line offers to copy, retry and fork. Only the last turn's does.
    pub acts: bool,
    /// Elapsed time, when known.
    pub d: Option<String>,
    /// Tokens this turn, when known.
    pub tok: Option<String>,
    /// Tokens per second, when known.
    pub tps: Option<String>,
    /// Cache hit percentage, when known.
    pub cache: Option<String>,
    /// Turn cost, when known.
    pub cost: Option<String>,
    /// Cached, new and written token counts.
    pub split: [u64; 3],
    /// Progress from 0 to 1 for the token bar.
    pub p: f64,
    /// Whether the turn ended with an error.
    pub failed: bool,
}

/// Drawing contract for one token style.
pub trait TokenLook: Sync {
    /// The line shown while a turn runs.
    fn run(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
    /// The line that closes a finished turn.
    fn end(&self, view: &TokenView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
}

/// Every tokens style. A new one is a file in this folder and a row here.
pub static STYLES: Styles<TokensStyle, dyn TokenLook> = Styles {
    name: "tokens",
    all: &[
        StyleEntry {
            choice: TokensStyle::Line,
            name: "One line",
            note: "Plain and small",
            look: &line::Line,
        },
        StyleEntry {
            choice: TokensStyle::Chips,
            name: "Chips",
            note: "Each number in its own colour",
            look: &chips::Chips,
        },
        StyleEntry {
            choice: TokensStyle::Bar,
            name: "Token bar",
            note: "See what was cached, new and written",
            look: &bar::TokenBar,
        },
        StyleEntry {
            choice: TokensStyle::Trace,
            name: "Speed trace",
            note: "The speed as a moving line",
            look: &trace::Trace,
        },
        StyleEntry {
            choice: TokensStyle::Ledger,
            name: "Ledger",
            note: "Numbers over labels, easy to scan",
            look: &ledger::Ledger,
        },
    ],
    get: |choices| choices.tokens,
    set: |choices, choice| choices.tokens = choice,
};

fn run_view(state: &AppState) -> TokenView {
    let (word, hue) = match state.view.member_state {
        MemberState::Thinking if state.view.mode == PermissionMode::Plan => ("planning", Hue::Vio),
        MemberState::Thinking => ("thinking", Hue::Vio),
        MemberState::Tool => ("working", Hue::Ok),
        MemberState::NeedsYou => ("needs you", Hue::Acc),
        MemberState::Idle => ("ready", Hue::Line),
    };
    let duration_ms = state.view.turn_ms(state.tick_ms);
    let usage = diff_usage(state.view.usage, state.view.turn_start_usage);
    let cost_micros = ((state.view.cost_usd - state.view.turn_start_cost).max(0.0) * 1_000_000.0).round() as u64;
    let mut view = build_view(
        word,
        hue,
        state.view.turn_started_ms.map(|_| duration_ms),
        usage,
        cost_micros,
    );
    let spec = crate::modes::spec(state.view.mode);
    view.mode = Some((spec.name.to_owned(), spec.hue));
    if !state.view.model.id.is_empty() {
        view.model = Some(state.model_name().to_owned());
    }
    if let Some(live) = state.view.speed.tokens_per_second(state.tick_ms) {
        view.tps = Some(live.to_string());
    }
    view.p = state.context_share().unwrap_or(0.0);
    view
}

fn end_view(state: &AppState, item: &TranscriptItem, acts: bool) -> Option<TokenView> {
    let TranscriptItem::TurnEnd {
        mode,
        model,
        duration_ms,
        usage,
        cost_micros,
        failed,
        ..
    } = item
    else {
        return None;
    };
    let mut view = build_view("", Hue::Line, Some(*duration_ms), *usage, *cost_micros);
    let spec = crate::modes::spec(*mode);
    view.mode = Some((spec.name.to_owned(), spec.hue));
    if !model.id.is_empty() {
        view.model = Some(state.model_label(model).to_owned());
    }
    view.acts = acts;
    view.failed = *failed;
    Some(view)
}

fn build_view(word: &str, hue: Hue, duration_ms: Option<u64>, usage: TokenUsage, cost_micros: u64) -> TokenView {
    let total = usage.input_tokens + usage.output_tokens + usage.cache_read_tokens;
    let d = duration_ms.filter(|ms| *ms > 0).map(fmt_duration);
    let tok = (total > 0).then(|| fmt_short(total));
    let tps = match duration_ms {
        // Speed is what the model wrote; what it read says nothing about it.
        Some(ms) if ms > 0 && usage.output_tokens > 0 => {
            let speed = usage.output_tokens as f64 / (ms as f64 / 1000.0);
            Some(speed.round().max(1.0).to_string())
        }
        _ => None,
    };
    let denom = usage.input_tokens + usage.cache_read_tokens;
    let cache = (denom > 0).then(|| {
        format!(
            "{}%",
            (usage.cache_read_tokens as f64 / denom as f64 * 100.0).round() as u64
        )
    });
    let cost = (cost_micros > 0).then(|| format!("${:.2}", cost_micros as f64 / 1_000_000.0));
    TokenView {
        word: word.to_owned(),
        hue,
        mode: None,
        model: None,
        acts: false,
        d,
        tok,
        tps,
        cache,
        cost,
        split: [usage.cache_read_tokens, usage.input_tokens, usage.output_tokens],
        p: 0.5,
        failed: false,
    }
}

fn diff_usage(now: TokenUsage, start: TokenUsage) -> TokenUsage {
    TokenUsage {
        input_tokens: now.input_tokens.saturating_sub(start.input_tokens),
        output_tokens: now.output_tokens.saturating_sub(start.output_tokens),
        cache_read_tokens: now.cache_read_tokens.saturating_sub(start.cache_read_tokens),
        cache_write_tokens: 0,
    }
}

/// Renders the running line from the app state.
pub fn run_blocks(state: &AppState, width: u16, ctx: &DrawCtx) -> Vec<Block> {
    let view = run_view(state);
    STYLES.look(&state.styles).run(&view, width, ctx)
}

/// Renders the finished turn line from a transcript item.
pub fn end_blocks(state: &AppState, item: &TranscriptItem, width: u16, ctx: &DrawCtx) -> Option<Vec<Block>> {
    let last = state
        .view
        .transcript
        .iter()
        .rev()
        .find(|item| matches!(item, TranscriptItem::TurnEnd { .. }));
    let acts = !state.view.is_busy() && last.is_some_and(|last| std::ptr::eq(last, item));
    let view = end_view(state, item, acts)?;
    Some(STYLES.look(&state.styles).end(&view, width, ctx))
}

/// Head of a running line: spinner and shimmering phase word.
pub(super) fn head(view: &TokenView, ctx: &DrawCtx, pal: Palette) -> Segs {
    let mut out = vec![(
        format!("{} ", spin_glyph(ctx.motion, ctx.tick_ms)),
        pal.fg(pal.hue_color(view.hue)),
    )];
    let base = pal.fg(pal.hue_color(view.hue));
    out.extend(shim(&view.word, ctx.tick_ms, ctx.motion, base, pal));
    out
}

/// Left and right runs on one line; the right side gives way first.
pub(super) fn line(left: Segs, right: Segs, width: u16, pal: Palette) -> Block {
    let width = usize::from(width);
    for candidate in [right.clone(), right.into_iter().take(1).collect(), Vec::new()] {
        if left.iter().map(|(t, _)| t.chars().count()).sum::<usize>()
            + candidate.iter().map(|(t, _)| t.chars().count()).sum::<usize>()
            + 2
            <= width
        {
            return crate::kit::plain(crate::kit::lr(left, candidate, width, pal));
        }
    }
    crate::kit::plain(left)
}

/// Stop hint for running lines.
pub(super) fn stop(pal: Palette) -> Segs {
    vec![("esc".to_owned(), pal.key()), (" to stop".to_owned(), pal.line())]
}

/// Copy, retry and fork hints for finished lines.
pub(super) fn acts(pal: Palette) -> Segs {
    vec![
        ("copy".to_owned(), pal.dim()),
        (" · ".to_owned(), pal.line()),
        ("retry".to_owned(), pal.dim()),
        (" · ".to_owned(), pal.line()),
        ("fork".to_owned(), pal.dim()),
    ]
}

/// Narrow widths drop secondary columns.
pub(super) fn narrow(width: u16) -> bool {
    width < 66
}

/// Leading tick and duration for finished lines.
pub(super) fn done(view: &TokenView, pal: Palette) -> Segs {
    let mark = if view.failed {
        ("✗ ", pal.err())
    } else {
        ("✓ ", pal.ok())
    };
    let mut out = vec![(mark.0.to_owned(), mark.1)];
    if let Some(d) = &view.d {
        out.push((format!("{d}  "), pal.ink()));
    }
    out
}

/// Format a token count short.
pub(super) fn short(n: u64) -> String {
    fmt_short(n)
}

/// Style helper for hue text on its tint.
pub(super) fn hue_on_tint(hue: Hue, pal: Palette, bold: bool) -> Style {
    let style = pal.fg(pal.hue_color(hue)).bg(pal.tint(hue));
    if bold {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}
