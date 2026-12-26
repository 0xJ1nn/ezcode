//! The rows of setup and of the model picker: one look for both, so what is learned in one works in the other.

use ez_models::ModelEntry;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{ScrollMetrics, Segs, clip, pad, put_right, put_str, scrollbar, search_field, select_row, wrap_text};
use crate::prompt::wrap::cells;
use crate::store::picks::{Line, PickRow};
use crate::store::{AppState, Screen};
use crate::theme::Palette;

/// The least width at which models have their numbers beside them.
const COLUMNS_FROM: u16 = 52;

/// What a row says, left and right.
struct Words {
    left: Segs,
    right: Segs,
}

/// Draws one row, lit when it is picked, and makes it clickable.
pub(super) fn put_row(
    buf: &mut Buffer,
    row: Rect,
    (left, right): (&Segs, &Segs),
    (picked, hit): (bool, String),
    state: &mut AppState,
    pal: Palette,
) {
    let whole = Rect::new(row.x.saturating_sub(2), row.y, row.width + 2, 1);
    if picked {
        select_row(buf, whole.x, row.y, whole.width, pal);
    }
    let taken: usize = right.iter().map(|(text, _)| cells(text)).sum();
    let taken = if taken == 0 { 1 } else { taken as u16 + 2 };
    put_clipped(buf, row.x, row.y, row.width.saturating_sub(taken), left);
    put_right(buf, row.right() - 1, row.y, right);
    state.add_hit(whole, hit);
}

/// Writes the segments, the last one with an ellipsis where there is no room for the rest of it.
fn put_clipped(buf: &mut Buffer, mut x: u16, y: u16, width: u16, segs: &Segs) {
    let end = x + width;
    for (text, style) in segs {
        let room = end.saturating_sub(x);
        x = put_str(buf, x, y, room, &clip(text, usize::from(room)), *style);
    }
}

/// The search field, and what there is to find at its right.
pub(super) fn draw_search(buf: &mut Buffer, row: Rect, note: &str, state: &AppState, pal: Palette) {
    let width = row.width.saturating_sub(20).clamp(12, 40).min(row.width);
    search_field(
        buf,
        Rect::new(row.x, row.y, width, 1),
        &state.query,
        "type to search",
        pal,
    );
    if usize::from(row.width - width) > cells(note) + 2 {
        put_right(buf, row.right() - 1, row.y, &[(note, pal.dim())]);
    }
}

/// The heading over a list of models.
pub(super) fn draw_table_head(buf: &mut Buffer, row: Rect, pal: Palette) {
    put_str(
        buf,
        row.x + 2,
        row.y,
        row.width.saturating_sub(2),
        "newest first",
        pal.vio(),
    );
    if row.width >= COLUMNS_FROM {
        put_right(buf, row.right() - 1, row.y, &[("context   in/out per 1M", pal.dim())]);
    }
}

/// Draws the lines with the picked one in sight. `hit` is what a click on a row is called.
pub(super) fn draw_lines(buf: &mut Buffer, area: Rect, lines: &[Line], hit: &str, state: &mut AppState, pal: Palette) {
    let count = lines.iter().filter(|line| matches!(line, Line::Row(_))).count();
    if count == 0 {
        let why = wrap_text(nothing(state), usize::from(area.width));
        for (line, y) in why.iter().zip(area.y..area.bottom()) {
            put_str(buf, area.x, y, area.width, line, pal.dim());
        }
        return;
    }
    state.selected = state.selected.min(count - 1);
    let view = usize::from(area.height);
    let first = first_shown(lines, state.selected, view, state.pick.top);
    state.pick.top = first;
    let mut index = lines[..first]
        .iter()
        .filter(|line| matches!(line, Line::Row(_)))
        .count();
    for (line, y) in lines.iter().skip(first).zip(area.y..area.bottom()) {
        match line {
            Line::Gap => {}
            Line::Head(title) => {
                put_str(buf, area.x, y, area.width, title, pal.vio());
            }
            Line::Row(row) => {
                let picked = index == state.selected;
                let words = words(row, picked, area.width, state, pal);
                let place = Rect::new(area.x, y, area.width, 1);
                let click = (picked, format!("{hit}:{index}"));
                put_row(buf, place, (&words.left, &words.right), click, state, pal);
                index += 1;
            }
        }
    }
    if first == 0 {
        // Only a list that has moved needs to tell how far.
        return;
    }
    let metrics = ScrollMetrics {
        total: lines.len(),
        view,
        off: first,
    };
    scrollbar(buf, area.right(), area.y, area.height, metrics, pal);
}

/// The first line to show: `top` as long as the picked row and the heading right above it are in sight from there.
fn first_shown(lines: &[Line], selected: usize, view: usize, top: usize) -> usize {
    let mut rows = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| matches!(line, Line::Row(_)));
    let at = rows.nth(selected).map_or(0, |(at, _)| at);
    let is_headed = view > 1 && at > 0 && matches!(lines[at - 1], Line::Head(_));
    let least = (at + 1).saturating_sub(view);
    let most = at - usize::from(is_headed);
    top.min(lines.len().saturating_sub(view)).clamp(least, most.max(least))
}

fn nothing(state: &AppState) -> &'static str {
    let searching = !state.query.trim().is_empty();
    match (state.pick.provider.is_some(), searching) {
        (true, false) => "No models are listed here yet. Type the name of one to use it.",
        (true, true) => "Nothing fits.",
        (false, _) => "Nothing fits. Write provider/model to use a model that is not listed.",
    }
}

fn words(row: &PickRow, picked: bool, width: u16, state: &AppState, pal: Palette) -> Words {
    let in_setup = state.screen == Screen::Onboarding;
    match row {
        PickRow::Provider(name) if in_setup => setup_provider(name, picked, state, pal),
        PickRow::Provider(name) => picker_provider(name, picked, state, pal),
        PickRow::NewServer if in_setup => {
            let about = "any address that speaks the OpenAI format";
            plain("Another server", 19, about, picked, pal)
        }
        PickRow::NewServer => leads_on("Another server", "add its address", picked, pal),
        PickRow::All => {
            let title = format!("All {} providers", state.offered().len());
            if in_setup {
                plain(&title, 19, "or type to search", picked, pal)
            } else {
                leads_on(&title, "", picked, pal)
            }
        }
        PickRow::Model(model) => match state.catalog.get(model) {
            Some(entry) if state.pick.provider.is_some() => listed_model(entry, picked, width, state, pal),
            _ => found_model(&model.id, picked, *model == state.view.model, pal),
        },
        PickRow::Written(model) => Words {
            left: vec![
                ("  ".to_owned(), pal.text()),
                (model.id.clone(), name_style(picked, pal)),
            ],
            right: vec![("use as written".to_owned(), pal.dim())],
        },
    }
}

fn name_style(picked: bool, pal: Palette) -> ratatui::style::Style {
    if picked { pal.ink_bold() } else { pal.text() }
}

/// A name padded to its column, with a space after one that is longer.
fn column(name: &str, width: usize) -> String {
    if cells(name) < width {
        pad(name, width)
    } else {
        format!("{name} ")
    }
}

fn plain(title: &str, width: usize, about: &str, picked: bool, pal: Palette) -> Words {
    Words {
        left: vec![
            ("○ ".to_owned(), pal.line()),
            (column(title, width), name_style(picked, pal)),
            (about.to_owned(), pal.dim()),
        ],
        right: Vec::new(),
    }
}

/// A row of the picker that is not connected and leads to where it gets connected.
fn leads_on(title: &str, how: &str, picked: bool, pal: Palette) -> Words {
    let name = if picked { pal.ink_bold() } else { pal.dim() };
    Words {
        left: vec![
            ("○ ".to_owned(), pal.line()),
            (column(title, 22), name),
            (how.to_owned(), pal.line()),
        ],
        right: vec![("›".to_owned(), pal.line())],
    }
}

/// `56 models`, or nothing while none are listed.
pub(super) fn model_count(provider: &str, state: &AppState) -> String {
    match state.catalog.models_of(provider).count() {
        0 => String::new(),
        1 => "1 model".to_owned(),
        many => format!("{many} models"),
    }
}

fn setup_provider(name: &str, picked: bool, state: &AppState, pal: Palette) -> Words {
    let title = state.provider_title(name);
    let Some(how) = state.connected_how(name) else {
        let about = match state.takes_no_key(name) {
            true => "not running",
            false => crate::store::picks::known_for(name),
        };
        return plain(&title, 19, about, picked, pal);
    };
    let right = model_count(name, state);
    Words {
        left: vec![
            ("✓ ".to_owned(), pal.ok()),
            (column(&title, 19), name_style(picked, pal)),
            (how, pal.dim()),
        ],
        right: vec![(right, pal.dim())],
    }
}

fn picker_provider(name: &str, picked: bool, state: &AppState, pal: Palette) -> Words {
    let title = state.provider_title(name);
    let in_use = name == state.view.model.provider;
    if !state.connected().iter().any(|known| known == name) {
        let how = if state.takes_no_key(name) {
            "not running"
        } else {
            "add a key"
        };
        return leads_on(&title, how, picked, pal);
    }
    let mut right = Vec::new();
    if in_use {
        right.push(("in use  ".to_owned(), pal.acc()));
    } else if state.provider_is_local(name) {
        right.push(("local  ".to_owned(), pal.dim()));
    }
    right.push(("›".to_owned(), pal.line()));
    Words {
        left: vec![
            ("✓ ".to_owned(), pal.ok()),
            (column(&title, 22), name_style(picked, pal)),
            (model_count(name, state), pal.dim()),
        ],
        right,
    }
}

/// A model of the provider that is open, with what it holds and costs.
fn listed_model(entry: &ModelEntry, picked: bool, width: u16, state: &AppState, pal: Palette) -> Words {
    let in_use = entry.model_id() == state.view.model;
    let label = entry.label.trim();
    let name = if label.is_empty() { entry.id.as_str() } else { label };
    let left = vec![
        (if in_use { "● " } else { "  " }.to_owned(), pal.acc()),
        (name.to_owned(), name_style(picked, pal)),
    ];
    if width < COLUMNS_FROM {
        return Words {
            left,
            right: Vec::new(),
        };
    }
    let costs = price(entry.input_per_million, entry.output_per_million);
    let style = if costs == FREE { pal.ok() } else { pal.dim() };
    let right = vec![
        (format!("{:>5}  ", context(entry.context_window)), pal.dim()),
        (format!("{costs:>14}"), style),
    ];
    Words { left, right }
}

/// A model found among all connected providers, by the name it is asked for with.
fn found_model(id: &str, picked: bool, in_use: bool, pal: Palette) -> Words {
    let note = if in_use { "in use" } else { "" };
    Words {
        left: vec![("  ".to_owned(), pal.text()), (id.to_owned(), name_style(picked, pal))],
        right: vec![(note.to_owned(), pal.acc())],
    }
}

const FREE: &str = "free";

/// What a million tokens cost, in and out. Nothing when that is not known.
fn price(input: Option<f64>, output: Option<f64>) -> String {
    let (Some(input), Some(output)) = (input, output) else {
        return String::new();
    };
    if input == 0.0 && output == 0.0 {
        return FREE.to_owned();
    }
    // Two places for what costs cents, three for what costs less.
    let dollars = |cost: f64| {
        if cost > 0.0 && cost < 0.01 {
            format!("${cost:.3}")
        } else {
            format!("${cost:.2}")
        }
    };
    format!("{:>6}{:>7}", dollars(input), format!(" {}", dollars(output)))
}

/// How much a model can hold: `1M`, `500K`.
pub(super) fn context(tokens: u64) -> String {
    match tokens {
        0 => String::new(),
        1..1_000 => tokens.to_string(),
        1_000..999_500 => format!("{}K", (tokens + 500) / 1_000),
        _ => format!("{:.1}M", tokens as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

#[cfg(test)]
mod tests {
    use super::{context, first_shown, price};
    use crate::store::picks::{Line, PickRow};

    #[test]
    fn numbers_are_short_and_stand_under_each_other() {
        assert_eq!(price(Some(0.15), Some(0.6)), " $0.15  $0.60");
        assert_eq!(price(Some(2.0), Some(10.0)), " $2.00 $10.00");
        assert_eq!(price(Some(0.0), Some(0.0)), "free");
        assert_eq!(price(Some(0.004), Some(1.0)), "$0.004  $1.00");
        assert_eq!(price(None, Some(1.0)), "");
        let shown = [0, 512, 131_072, 500_000, 999_999, 1_048_576, 2_500_000].map(context);
        assert_eq!(shown, ["", "512", "131K", "500K", "1M", "1M", "2.5M"]);
    }

    #[test]
    fn the_list_moves_only_as_far_as_the_picked_row_needs() {
        let row = || Line::Row(PickRow::NewServer);
        let lines = [
            Line::Head("a".to_owned()),
            row(),
            row(),
            Line::Gap,
            Line::Head("b".to_owned()),
            row(),
        ];
        assert_eq!(first_shown(&lines, 0, 3, 0), 0);
        assert_eq!(first_shown(&lines, 1, 3, 0), 0);
        assert_eq!(first_shown(&lines, 2, 3, 0), 3);
        assert_eq!(
            first_shown(&lines, 1, 3, 3),
            2,
            "up again, and no further than it needs"
        );
        assert_eq!(first_shown(&lines, 0, 3, 2), 0, "with the heading above it");
        assert_eq!(first_shown(&lines, 2, 3, 40), 3, "a list that became shorter");
        assert_eq!(first_shown(&lines, 2, 9, 0), 0);
    }
}
