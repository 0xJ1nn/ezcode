//! The numbers of the session, under the prompt and nowhere else, then the two ways to find anything.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::kit::{fmt_percent, fmt_short, gauge_with, put_str};
use crate::prompt::wrap::cells;
use crate::store::AppState;
use crate::styles::DrawCtx;
use crate::theme::Hue;

const CONTEXT: &str = "header:ctx";
const USAGE: &str = "stage:cost";
const COMMANDS: &str = "key:palette";
const HELP: &str = "key:keys";

type Part = (String, Style, Option<&'static str>);

/// Draws right to left from `edge`. `from` is the first free cell after the controls. Returns what can be clicked.
pub(super) fn draw(ctx: &mut DrawCtx, state: &AppState, y: u16, from: u16, edge: u16) -> Vec<(Rect, &'static str)> {
    let room = usize::from(edge.saturating_sub(from + 1));
    // What does not fit gives way in order: the words of the hints, the hairline meter, the token count, "cache".
    let parts = (0..5)
        .map(|level| build(ctx, state, level))
        .find(|parts| width(parts) <= room)
        .unwrap_or_else(|| build(ctx, state, 5));
    let mut x = edge.saturating_sub(width(&parts) as u16).max(from);
    let mut hits = Vec::new();
    for (text, style, target) in parts {
        let len = cells(&text) as u16;
        put_str(ctx.buf, x, y, len, &text, style);
        if let Some(target) = target {
            hits.push((Rect::new(x, y, len, 1), target));
        }
        x = x.saturating_add(len);
    }
    hits
}

/// The width of the numbers at their shortest, with nothing left out.
pub(super) fn least(ctx: &DrawCtx, state: &AppState) -> u16 {
    width(&build(ctx, state, 4)) as u16
}

fn width(parts: &[Part]) -> usize {
    parts.iter().map(|(text, ..)| cells(text)).sum()
}

fn build(ctx: &DrawCtx, state: &AppState, level: u8) -> Vec<Part> {
    let pal = ctx.pal;
    let mut parts: Vec<Part> = Vec::new();
    let sep = |parts: &mut Vec<Part>| parts.push((" · ".to_owned(), pal.line(), None));
    let used = state.view.context_tokens;
    let mut has_metrics = false;
    if level < 5 && used > 0 {
        has_metrics = true;
        let share = state.context_share();
        if let (Some(share), true) = (share, level < 2) {
            let meter = gauge_with('━', share, 6, &[Hue::Acc, Hue::Vio, Hue::Rose, Hue::Err], pal);
            parts.extend(meter.into_iter().map(|(text, style)| (text, style, Some(CONTEXT))));
            parts.push((" ".to_owned(), pal.text(), Some(CONTEXT)));
        }
        if level < 3 || share.is_none() {
            parts.push((fmt_short(used), pal.ink_bold(), Some(CONTEXT)));
        }
        if let Some(share) = share {
            let lead = if level < 3 { " (" } else { "" };
            let tail = if level < 3 { ")" } else { "" };
            parts.push((format!("{lead}{}{tail}", fmt_percent(share)), pal.dim(), Some(CONTEXT)));
        }
        if let Some(cached) = state.view.cache_percent() {
            sep(&mut parts);
            parts.push((format!("{cached}%"), pal.dim(), Some(USAGE)));
            let word = if level < 4 { " cache" } else { "c" };
            parts.push((word.to_owned(), pal.dim(), Some(USAGE)));
        }
    }
    if let Some(cost) = state.view.cost() {
        if has_metrics {
            sep(&mut parts);
        }
        has_metrics = true;
        parts.push((
            format!("${cost:.2}"),
            pal.ok().add_modifier(Modifier::BOLD),
            Some(USAGE),
        ));
    }
    if has_metrics {
        parts.push(("   ".to_owned(), pal.text(), None));
    }
    let words = level < 1;
    parts.push(("/".to_owned(), pal.ink_bold(), Some(COMMANDS)));
    parts.push((
        if words { " cmds  " } else { "  " }.to_owned(),
        pal.dim(),
        Some(COMMANDS),
    ));
    parts.push(("?".to_owned(), pal.ink_bold(), Some(HELP)));
    if words {
        parts.push((" help".to_owned(), pal.dim(), Some(HELP)));
    }
    parts
}
