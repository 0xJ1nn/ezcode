//! What the session used: money, tokens, cache and time, turn by turn.

use ez_protocol::TokenUsage;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{
    Pane, Tile, columns, facts, fmt_duration, fmt_percent, fmt_short, put_center, put_gauge, put_right, put_segs,
    put_str, spread, wrap_text,
};
use crate::prompt::wrap::cells;
use crate::screens::header::{draw_header, draw_keys};
use crate::store::{AppState, TranscriptItem};
use crate::theme::{Hue, Palette};

/// One finished turn.
pub(super) struct Turn {
    pub(super) usage: TokenUsage,
    pub(super) cost_micros: u64,
    pub(super) ms: u64,
}

impl Turn {
    pub(super) fn tokens(&self) -> u64 {
        self.usage.input_tokens + self.usage.output_tokens + self.usage.cache_read_tokens
    }
}

/// Renders the token and cost Usage screen.
pub fn draw_usage(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    draw_keys(buf, area, &[("esc", "back", "key:back")], state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let usage = state.view.usage;
    let total = usage.input_tokens + usage.output_tokens + usage.cache_read_tokens;
    if total == 0 {
        state.page_scroll = 0;
        Pane::new(Hue::Ok, &[("usage", pal.ink_bold())]).draw(buf, page, pal);
        let y = page.y + page.height / 2;
        put_center(buf, page.x, page.width, y - 1, &[("No usage yet.", pal.ink())]);
        let hint = "Tokens and cost appear here after the first turn.";
        put_center(buf, page.x, page.width, y + 1, &[(hint, pal.dim())]);
        return;
    }
    let turns = turns(state);
    let roomy = area.width >= 100 && page.height >= 30;
    if !roomy {
        super::usage_compact::draw(buf, page, state, &turns, pal);
        return;
    }
    state.page_scroll = 0;
    let tiles_h = 8;
    draw_tiles(
        buf,
        Rect {
            height: tiles_h,
            ..page
        },
        state,
        &turns,
        pal,
    );
    let rest = Rect::new(page.x, page.y + tiles_h, page.width, page.height - tiles_h);
    let left = Rect {
        width: page.width * 11 / 20,
        ..rest
    };
    let right = Rect::new(left.right(), rest.y, page.width - left.width, rest.height);
    // The graph above, and the same turns in numbers under it.
    let graph = Rect {
        height: 13.min(left.height),
        ..left
    };
    draw_turns(buf, graph, &turns, state.view.is_busy() || state.view.turn_active, pal);
    let list = Rect::new(left.x, graph.bottom(), left.width, left.bottom() - graph.bottom());
    if list.height > 4 {
        draw_list(buf, list, &turns, pal);
    }
    let kinds = Rect {
        height: 13.min(right.height),
        ..right
    };
    draw_kinds(buf, kinds, usage, pal);
    let below = Rect::new(right.x, kinds.bottom(), right.width, right.bottom() - kinds.bottom());
    if below.height > 4 {
        draw_model(buf, below, state, pal);
    }
}

pub(super) fn turns(state: &AppState) -> Vec<Turn> {
    let turn = |item: &TranscriptItem| match item {
        TranscriptItem::TurnEnd {
            duration_ms,
            usage,
            cost_micros,
            ..
        } => Some(Turn {
            usage: *usage,
            cost_micros: *cost_micros,
            ms: *duration_ms,
        }),
        _ => None,
    };
    state.view.transcript.iter().filter_map(turn).collect()
}

/// Each value as a part of the largest.
fn parts(turns: &[Turn], value: impl Fn(&Turn) -> f64) -> Vec<f32> {
    let values: Vec<f64> = turns.iter().map(value).collect();
    let most = values.iter().copied().fold(0.0, f64::max);
    let share = |value: f64| if most > 0.0 { (value / most) as f32 } else { 0.0 };
    values.into_iter().map(share).collect()
}

struct TileData {
    title: &'static str,
    value: String,
    unit: String,
    hue: Hue,
    top: Hue,
    parts: Vec<f32>,
}

fn tile_data(state: &AppState, turns: &[Turn]) -> [TileData; 4] {
    let usage = state.view.usage;
    let total = usage.input_tokens + usage.output_tokens + usage.cache_read_tokens;
    let spent = state
        .view
        .cost()
        .map_or_else(|| "—".to_owned(), |cost| format!("${cost:.2}"));
    let spent_unit = if state.view.cost().is_some() {
        "this session"
    } else {
        "price not known"
    };
    let cached = state.view.cache_percent().unwrap_or(0);
    let read = usage.input_tokens + usage.cache_read_tokens;
    let flow = format!("{} in, {} out", fmt_short(read), fmt_short(usage.output_tokens));
    let cached_share = |turn: &Turn| {
        let read = turn.usage.input_tokens + turn.usage.cache_read_tokens;
        turn.usage.cache_read_tokens as f64 / read.max(1) as f64
    };
    [
        TileData {
            title: "spent",
            value: spent,
            unit: spent_unit.to_owned(),
            hue: Hue::Ok,
            top: Hue::Cyan,
            parts: parts(turns, |turn| turn.cost_micros as f64),
        },
        TileData {
            title: "tokens",
            value: fmt_short(total),
            unit: flow,
            hue: Hue::Acc,
            top: Hue::Cyan,
            parts: parts(turns, |turn| turn.tokens() as f64),
        },
        TileData {
            title: "cache",
            value: format!("{cached}%"),
            unit: "read from the cache".to_owned(),
            hue: Hue::Vio,
            top: Hue::Acc,
            parts: parts(turns, cached_share),
        },
        TileData {
            title: "time",
            value: fmt_duration(turns.iter().map(|turn| turn.ms).sum()),
            unit: "in finished turns".to_owned(),
            hue: Hue::Rose,
            top: Hue::Vio,
            parts: parts(turns, |turn| turn.ms as f64),
        },
    ]
}

fn draw_tile(buf: &mut Buffer, area: Rect, data: &TileData, pal: Palette) {
    Tile {
        title: data.title,
        value: &data.value,
        unit: &data.unit,
        hue: data.hue,
        top: data.top,
        parts: &data.parts,
    }
    .draw(buf, area, pal);
}

fn draw_tiles(buf: &mut Buffer, area: Rect, state: &AppState, turns: &[Turn], pal: Palette) {
    let data = tile_data(state, turns);
    let width = area.width / 4;
    for (index, tile) in data.iter().enumerate() {
        let x = area.x + index as u16 * width;
        let width = if index == 3 { area.right() - x } else { width };
        draw_tile(buf, Rect::new(x, area.y, width, area.height), tile, pal);
    }
}

/// All four tiles in a two by two grid for narrow windows.
pub(super) fn draw_tile_grid(buf: &mut Buffer, area: Rect, state: &AppState, turns: &[Turn], pal: Palette) {
    let data = tile_data(state, turns);
    let cell_w = area.width / 2;
    let cell_h = area.height / 2;
    for (index, tile) in data.iter().enumerate() {
        let column = index % 2;
        let row = index / 2;
        let x = area.x + column as u16 * cell_w;
        let width = if column == 1 { area.right() - x } else { cell_w };
        let y = area.y + row as u16 * cell_h;
        let height = if row == 1 { area.bottom() - y } else { cell_h };
        draw_tile(buf, Rect::new(x, y, width, height), tile, pal);
    }
}

pub(super) fn draw_turns(buf: &mut Buffer, area: Rect, turns: &[Turn], running: bool, pal: Palette) {
    let title = [("tokens by turn", pal.ink_bold())];
    let most = turns.iter().map(Turn::tokens).max().unwrap_or(0);
    let peak = format!("{} at most", fmt_short(most));
    let right = [(peak.as_str(), pal.dim())];
    let inner = Pane::new(Hue::Acc, &title).right(&right).draw(buf, area, pal);
    if inner.height < 4 {
        return;
    }
    if turns.is_empty() {
        let y = inner.y + inner.height / 2;
        let hint = if running {
            "The first turn is still running."
        } else {
            "No finished turns yet."
        };
        put_center(buf, inner.x, inner.width, y, &[(hint, pal.dim())]);
        return;
    }
    let place = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height.saturating_sub(3),
    );
    let values = spread(&parts(turns, |turn| turn.tokens() as f64), place.width);
    columns(buf, place, &values, &[Hue::Acc, Hue::Cyan, Hue::Ok, Hue::Warn], pal);
    let (first, last) = ("first turn shown".to_owned(), format!("turn {}", turns.len()));
    put_str(buf, place.x, inner.bottom() - 1, place.width, &first, pal.line());
    let used = values
        .iter()
        .rposition(|value| *value > 0.0)
        .map_or(0, |at| at as u16 + 1);
    let end = place.x + used.max(cells(&first) as u16 + cells(&last) as u16 + 3);
    put_right(
        buf,
        end.min(place.right()),
        inner.bottom() - 1,
        &[(last, pal.ink_bold())],
    );
}

/// The turns in numbers, the last one first.
pub(super) fn draw_list(buf: &mut Buffer, area: Rect, turns: &[Turn], pal: Palette) {
    let title = [("turn by turn", pal.ink_bold())];
    let right = [("tokens   cached     time    cost", pal.dim())];
    let inner = Pane::new(Hue::Vio, &title).right(&right).draw(buf, area, pal);
    let most = turns.iter().map(Turn::tokens).max().unwrap_or(1).max(1);
    let gauge = inner.width.saturating_sub(48).min(30);
    for ((number, turn), y) in turns.iter().enumerate().rev().zip(inner.y..inner.bottom()) {
        let usage = turn.usage;
        let read = (usage.input_tokens + usage.cache_read_tokens).max(1);
        let cached = fmt_percent(usage.cache_read_tokens as f64 / read as f64);
        let cost = match turn.cost_micros {
            0 => "—".to_owned(),
            micros => format!("${:.3}", micros as f64 / 1_000_000.0),
        };
        let name = [("turn ", pal.dim()), (&format!("{:<4}", number + 1), pal.ink_bold())];
        let x = put_segs(buf, inner.x + 1, y, 10, &name);
        let share = turn.tokens() as f64 / most as f64;
        put_gauge(buf, (x, y), share, gauge, &[Hue::Vio, Hue::Rose], pal);
        let numbers = [
            (format!("{:>7}", fmt_short(turn.tokens())), pal.ink()),
            (format!("{cached:>9}"), pal.text()),
            (format!("{:>9}", fmt_duration(turn.ms)), pal.text()),
            (format!("{cost:>8}"), pal.ok()),
        ];
        put_right(buf, inner.right() - 2, y, &numbers);
    }
}

/// What kind of tokens they were. The kinds have different prices.
pub(super) fn draw_kinds(buf: &mut Buffer, area: Rect, usage: TokenUsage, pal: Palette) {
    let inner = Pane::new(Hue::Ok, &[("what they were", pal.ink_bold())]).draw(buf, area, pal);
    let total = (usage.input_tokens + usage.output_tokens + usage.cache_read_tokens).max(1);
    let kinds = [
        (
            "cached",
            "read again, for less",
            usage.cache_read_tokens,
            Hue::Ok,
            Hue::Cyan,
        ),
        ("new", "read the first time", usage.input_tokens, Hue::Acc, Hue::Vio),
        ("written", "by the model", usage.output_tokens, Hue::Vio, Hue::Rose),
    ];
    let step = if inner.height >= 10 { 3 } else { 2 };
    let top = inner.y + u16::from(step == 3);
    for ((name, about, tokens, hue, to), y) in kinds.into_iter().zip((top..).step_by(step)) {
        if y + 1 >= inner.bottom() {
            break;
        }
        let share = tokens as f64 / total as f64;
        let words = [
            ("■ ", pal.fg(pal.hue_color(hue))),
            (name, pal.ink_bold()),
            ("  ", pal.text()),
            (about, pal.dim()),
        ];
        put_segs(buf, inner.x + 1, y, inner.width.saturating_sub(16), &words);
        let size = [
            (format!("{}  ", fmt_short(tokens)), pal.ink_bold()),
            (fmt_percent(share), pal.dim()),
        ];
        put_right(buf, inner.right() - 1, y, &size);
        put_gauge(
            buf,
            (inner.x + 1, y + 1),
            share,
            inner.width.saturating_sub(2),
            &[hue, to],
            pal,
        );
    }
}

pub(super) fn draw_model(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let inner = Pane::new(Hue::Cyan, &[("prices", pal.ink_bold())]).draw(buf, area, pal);
    let model = &state.view.model;
    let entry = state.catalog.get(model);
    let price = |price: Option<f64>| match price {
        Some(price) => vec![
            (format!("${price:.2}"), pal.ink_bold()),
            (" per million".to_owned(), pal.dim()),
        ],
        None => vec![("not known".to_owned(), pal.dim())],
    };
    let rows = [
        ("model", vec![(format!("{}/{}", model.provider, model.id), pal.ink())]),
        ("new", price(entry.and_then(|entry| entry.input_per_million))),
        ("cached", price(entry.and_then(|entry| entry.cache_read_per_million))),
        ("written", price(entry.and_then(|entry| entry.output_per_million))),
    ];
    let place = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height - 1,
    );
    let y = facts(buf, place, &rows, Hue::Cyan, pal) + 1;
    let note = "An estimate from the list prices. Your provider's bill is what counts.";
    for (line, y) in wrap_text(note, usize::from(place.width)).iter().zip(y..inner.bottom()) {
        put_str(buf, place.x, y, place.width, line, pal.dim());
    }
}
