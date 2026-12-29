//! What fills the context and what the session used, on one page.

use ez_protocol::TokenUsage;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Segs, clip, fmt_duration, fmt_percent, fmt_short, pad};
use crate::screens::context_parts::{files_read, parts};
use crate::screens::diff::path_end;
use crate::screens::sheet::{Item, Sheet, draw_items};
use crate::store::{AppState, TranscriptItem};
use crate::theme::{Hue, Palette};

/// The files with the most in the context that are listed.
const FILES: usize = 6;

/// Draws the page over what is behind it.
pub fn draw_usage(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let sheet = Sheet {
        title: "usage and context",
        hue: Hue::Ok,
        width: 92,
        ask: None,
        note: "",
        keys: &[("c", "compact into a summary", "ctx:compact"), ("↑↓", "scroll", "")],
    };
    let mut items = Vec::new();
    context(&mut items, state, pal);
    used(&mut items, state, pal);
    if items.is_empty() {
        let words = "Tokens, cost and context show here after the first turn.";
        items.push(Item::Text(vec![(words.to_owned(), pal.dim())], Segs::new()));
    }
    let list = sheet.open(buf, area, items.len(), state, pal);
    draw_items(buf, list, &items, state, pal);
}

fn head(title: &str, right: String, pal: Palette) -> Item {
    Item::Head(vec![(title.to_owned(), pal.vio())], vec![(right, pal.dim())])
}

fn meter((name, about): (&str, &str), tokens: u64, share: f64, hue: Hue, pal: Palette) -> Item {
    let left = vec![
        ("■ ".to_owned(), pal.fg(pal.hue_color(hue))),
        (pad(name, 14), pal.text()),
        (about.to_owned(), pal.dim()),
    ];
    let right = vec![
        (format!("{:>7}", fmt_short(tokens)), pal.ink_bold()),
        (format!("{:>6}", fmt_percent(share)), pal.dim()),
    ];
    Item::Meter(left, share, [hue, Hue::Vio], right)
}

fn context(items: &mut Vec<Item>, state: &AppState, pal: Palette) {
    let used = state.view.context_tokens;
    if used == 0 {
        return;
    }
    items.push(head("context", state.model_name().to_owned(), pal));
    let about = match state.context_window() {
        Some(window) => format!("of {}", fmt_short(window)),
        None => "window not known".to_owned(),
    };
    items.push(meter(
        ("in use", &about),
        used,
        state.context_share().unwrap_or(0.0),
        Hue::Acc,
        pal,
    ));
    for part in parts(state) {
        let share = part.tokens as f64 / used as f64;
        items.push(meter((part.name, &part.detail), part.tokens, share, part.hue, pal));
    }
    for (path, tokens) in files_read(state).iter().take(FILES) {
        let left = vec![(format!("  read {}", path_end(path, 26)), pal.dim())];
        let share = *tokens as f64 / used as f64;
        let right = vec![(format!("{:>7}      ", fmt_short(*tokens)), pal.text())];
        items.push(Item::Meter(left, share, [Hue::Ok, Hue::Cyan], right));
    }
}

const fn sum(usage: TokenUsage) -> u64 {
    usage.input_tokens + usage.output_tokens + usage.cache_read_tokens
}

fn dollars(micros: u64) -> String {
    match micros {
        0 => "—".to_owned(),
        micros => format!("${:.3}", micros as f64 / 1_000_000.0),
    }
}

fn used(items: &mut Vec<Item>, state: &AppState, pal: Palette) {
    let usage = state.view.usage;
    let total = sum(usage);
    if total == 0 {
        return;
    }
    if !items.is_empty() {
        items.push(Item::Gap);
    }
    let spent = match state.view.cost() {
        Some(cost) => format!("{} · ${cost:.2}", fmt_short(total)),
        None => format!("{} · price not known", fmt_short(total)),
    };
    items.push(head("tokens", spent, pal));
    let share = |tokens: u64| tokens as f64 / total as f64;
    for (name, about, tokens, hue) in [
        ("cached", "read again, for less", usage.cache_read_tokens, Hue::Ok),
        ("new", "read the first time", usage.input_tokens, Hue::Acc),
        ("written", "by the model", usage.output_tokens, Hue::Rose),
    ] {
        items.push(meter((name, about), tokens, share(tokens), hue, pal));
    }
    items.extend([
        Item::Gap,
        head("turn by turn", "tokens   cached     time      cost".to_owned(), pal),
    ]);
    items.extend(turns(state, pal));
    prices(items, state, pal);
}

/// The finished turns in numbers, the last one first.
fn turns(state: &AppState, pal: Palette) -> Vec<Item> {
    let mut asked = "";
    let mut rows = Vec::new();
    for item in &state.view.transcript {
        match item {
            TranscriptItem::User { text, steer: false, .. } | TranscriptItem::Building { text, .. } => {
                asked = text.lines().next().unwrap_or_default()
            }
            TranscriptItem::TurnEnd {
                duration_ms,
                usage,
                cost_micros,
                ..
            } => {
                let read = (usage.input_tokens + usage.cache_read_tokens).max(1);
                let cached = fmt_percent(usage.cache_read_tokens as f64 / read as f64);
                let left = vec![
                    (format!("{:<4}", rows.len() + 1), pal.dim()),
                    (clip(asked, 40), pal.text()),
                ];
                let right = vec![
                    (fmt_short(sum(*usage)), pal.ink()),
                    (format!("{cached:>9}{:>9}", fmt_duration(*duration_ms)), pal.text()),
                    (format!("{:>10}", dollars(*cost_micros)), pal.ok()),
                ];
                rows.push(Item::Text(left, right));
            }
            TranscriptItem::User { .. }
            | TranscriptItem::Reply { .. }
            | TranscriptItem::Tool { .. }
            | TranscriptItem::Thinking { .. }
            | TranscriptItem::Plan { .. }
            | TranscriptItem::Todo { .. }
            | TranscriptItem::Notice { .. }
            | TranscriptItem::Error { .. } => {}
        }
    }
    if rows.is_empty() {
        rows.push(Item::Text(
            vec![("The first turn is still running.".to_owned(), pal.dim())],
            Segs::new(),
        ));
    }
    rows.reverse();
    rows
}

fn prices(items: &mut Vec<Item>, state: &AppState, pal: Palette) {
    let entry = state.catalog.get(&state.view.model);
    let price = |price: Option<f64>| price.map_or_else(|| "not known".to_owned(), |price| format!("${price:.2}"));
    items.extend([Item::Gap, head("prices", "per million tokens".to_owned(), pal)]);
    let mut words = Vec::new();
    for (name, cost) in [
        ("cached ", entry.and_then(|entry| entry.cache_read_per_million)),
        ("   new ", entry.and_then(|entry| entry.input_per_million)),
        ("   written ", entry.and_then(|entry| entry.output_per_million)),
    ] {
        words.extend([(name.to_owned(), pal.dim()), (price(cost), pal.ink())]);
    }
    items.push(Item::Text(words, Segs::new()));
    let note = "An estimate from the list prices. Your provider's bill is what counts.";
    items.push(Item::Text(vec![(note.to_owned(), pal.dim())], Segs::new()));
}
