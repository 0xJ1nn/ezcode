//! The lines of the model list. Only those on screen are written out, because the list can have hundreds.

use ez_protocol::ModelEntry;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{Segs, pad};
use crate::prompt::wrap::cells;
use crate::screens::pick_form::{about_key, field};
use crate::screens::sheet::{Item, Kind, draw_bar, list_top, put_item, settle};
use crate::store::AppState;
use crate::store::picks::{Line, PickRow, known_for};
use crate::theme::Palette;

/// The least width at which models have their numbers beside them.
const COLUMNS_FROM: u16 = 52;
/// Cells for the name of a provider.
const NAMES: usize = 24;

/// Draws the lines with the picked one in sight.
pub(super) fn draw_lines(buf: &mut Buffer, list: Rect, lines: &[Line], state: &mut AppState, pal: Palette) {
    if lines.is_empty() {
        let words = "Nothing fits. Write provider/model to use a model that is not listed.";
        put_item(buf, Rect { height: 1, ..list }, &text(words, pal), false, state, pal);
        return;
    }
    let kinds: Vec<Kind> = lines.iter().map(kind).collect();
    let picked = settle(&kinds, usize::from(list.height), state);
    let first = list_top(state.page_scroll, list, state).min(lines.len().saturating_sub(usize::from(list.height)));
    let mut index = kinds[..first].iter().filter(|kind| **kind == Kind::Row).count();
    for ((at, line), y) in lines.iter().enumerate().skip(first).zip(list.y..list.bottom()) {
        let item = item(line, index, picked == Some(at), list.width, state, pal);
        index += usize::from(kinds[at] == Kind::Row);
        let row = Rect { y, height: 1, ..list };
        put_item(
            buf,
            row,
            &item,
            picked == Some(at) && state.connect.is_none(),
            state,
            pal,
        );
        if matches!(line, Line::About(_)) && state.connect.is_some() {
            state.add_hit(row, "key:docs");
        }
    }
    draw_bar(buf, list, lines.len(), first, pal);
}

const fn kind(line: &Line) -> Kind {
    match line {
        Line::Head(_) | Line::Models(_) => Kind::Head,
        Line::Row(_) => Kind::Row,
        Line::Field(_) | Line::About(_) => Kind::Under,
        Line::Gap => Kind::Other,
    }
}

fn text(words: &str, pal: Palette) -> Item {
    Item::Text(vec![(words.to_owned(), pal.dim())], Segs::new())
}

fn item(line: &Line, index: usize, picked: bool, width: u16, state: &AppState, pal: Palette) -> Item {
    match line {
        Line::Gap => Item::Gap,
        Line::Head(title) => Item::Head(vec![(title.clone(), pal.dim())], Segs::new()),
        Line::Models(provider) => {
            let columns = if width >= COLUMNS_FROM {
                "context   in/out per 1M"
            } else {
                ""
            };
            let title = vec![("✓ ".to_owned(), pal.ok()), (state.provider_title(provider), pal.vio())];
            Item::Head(title, vec![(columns.to_owned(), pal.dim())])
        }
        Line::Field(name) => Item::Field(field(*name, state, pal)),
        Line::About(line) => Item::Under(about_key(*line, width, state, pal)),
        Line::Row(row) => {
            let (left, right) = words(row, picked, width, state, pal);
            Item::Row(left, right, format!("models:row:{index}"))
        }
    }
}

fn words(row: &PickRow, picked: bool, width: u16, state: &AppState, pal: Palette) -> (Segs, Segs) {
    match row {
        PickRow::Model(model) => match state.catalog.get(model) {
            Some(entry) => listed_model(entry, picked, width, state, pal),
            None => written_model(&model.id, picked, pal),
        },
        PickRow::Written(model) => written_model(&model.id, picked, pal),
        PickRow::NoModels(_) => {
            let words = "  No models are listed here. Type the name of one to use it.";
            (vec![(words.to_owned(), pal.dim())], Segs::new())
        }
        PickRow::Provider(name) => provider(name, picked, state, pal),
        PickRow::NewServer => {
            let about = "any address that speaks the OpenAI format";
            (
                named("○ ", pal.line(), "Another server", about, picked, pal),
                Segs::new(),
            )
        }
    }
}

fn name_style(picked: bool, pal: Palette) -> Style {
    if picked { pal.ink_bold() } else { pal.text() }
}

fn named(sign: &str, style: Style, title: &str, about: &str, picked: bool, pal: Palette) -> Segs {
    // A space after a name that is longer than its column.
    let title = if cells(title) < NAMES {
        pad(title, NAMES)
    } else {
        format!("{title} ")
    };
    vec![
        (sign.to_owned(), style),
        (title, name_style(picked, pal)),
        (about.to_owned(), pal.dim()),
    ]
}

/// `56 models`, or nothing while none are listed.
fn model_count(provider: &str, state: &AppState) -> String {
    match state.catalog.models_of(provider).count() {
        0 => String::new(),
        1 => "1 model".to_owned(),
        many => format!("{many} models"),
    }
}

fn provider(name: &str, picked: bool, state: &AppState, pal: Palette) -> (Segs, Segs) {
    let title = state.provider_title(name);
    if let Some(how) = state.connected_how(name) {
        return (named("✓ ", pal.ok(), &title, &how, picked, pal), Segs::new());
    }
    let about = if state.takes_no_key(name) {
        "not running"
    } else {
        known_for(name)
    };
    let count = vec![(model_count(name, state), pal.dim())];
    (named("○ ", pal.line(), &title, about, picked, pal), count)
}

/// A model that is in no list, by the name it is asked for with.
fn written_model(id: &str, picked: bool, pal: Palette) -> (Segs, Segs) {
    let left = vec![("  ".to_owned(), pal.text()), (id.to_owned(), name_style(picked, pal))];
    (left, vec![("use as written".to_owned(), pal.dim())])
}

/// A model with what it holds and costs.
fn listed_model(entry: &ModelEntry, picked: bool, width: u16, state: &AppState, pal: Palette) -> (Segs, Segs) {
    let in_use = entry.model_id() == state.view.model;
    let label = entry.label.trim();
    let name = if label.is_empty() { entry.id.as_str() } else { label };
    let left = vec![
        (if in_use { "● " } else { "  " }.to_owned(), pal.acc()),
        (name.to_owned(), name_style(picked, pal)),
    ];
    if width < COLUMNS_FROM {
        return (left, Segs::new());
    }
    let costs = price(entry.input_per_million, entry.output_per_million);
    let style = if costs == FREE { pal.ok() } else { pal.dim() };
    let right = vec![
        (format!("{:>5}  ", context(entry.context_window)), pal.dim()),
        (format!("{costs:>14}"), style),
    ];
    (left, right)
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
fn context(tokens: u64) -> String {
    match tokens {
        0 => String::new(),
        1..1_000 => tokens.to_string(),
        1_000..999_500 => format!("{}K", (tokens + 500) / 1_000),
        _ => format!("{:.1}M", tokens as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

#[cfg(test)]
mod tests {
    use super::{context, price};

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
}
