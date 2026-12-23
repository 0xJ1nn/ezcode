//! The model picker: ready-made sets, every model, and the providers.

use ez_models::{Catalog, ModelEntry, ModelSet};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{
    ScrollMetrics, button, clip, field, fmt_short, gauge_with, put_right, put_segs, put_str, scrollbar, select_row,
    wash,
};
use crate::screens::dialogs::center_dialog;
use crate::screens::login::{provider_hue, provider_label};
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::store::models::matching;
use crate::theme::{Hue, Palette};

const TABS: [&str; 3] = ["sets", "models", "providers"];

/// One line of a list: a name, a word about it, and something at the right edge.
struct Line {
    name: String,
    note: String,
    right: String,
}

/// Draws the picker over the session.
pub fn draw_models(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_behind(buf, area, state, pal);
    let tab = state.tab % TABS.len();
    let title = format!("model › {}", TABS[tab]);
    let inner = center_dialog(buf, area, (108, 28), (&title, Hue::Cyan), pal);
    let mut x = inner.x + 1;
    for (index, label) in TABS.iter().enumerate() {
        let text = format!(" {label} ");
        let style = if index == tab { pal.ink_rev() } else { pal.dim() };
        let end = put_str(buf, x, inner.y, 14, &text, style);
        state.add_hit(Rect::new(x, inner.y, end - x, 1), format!("models:tab:{index}"));
        x = end + 1;
    }
    let mut top = inner.y + 2;
    let foot = inner.bottom().saturating_sub(2);
    // A copy of the catalog shares its entries, so this costs nothing and leaves the state free to change.
    let catalog = if tab == 1 {
        state.catalog.clone()
    } else {
        Catalog::default()
    };
    let found = matching(&catalog, &state.query, &state.offered());
    if tab == 1 {
        let count = format!("{} found", found.len());
        let row = Rect::new(inner.x + 1, top, 44.min(inner.width.saturating_sub(2)), 1);
        field(buf, row, &state.query, "type to search", pal);
        put_str(buf, row.right() + 2, top, 20, &count, pal.dim());
        top += 2;
    }
    let place = Rect::new(inner.x, top, inner.width, foot.saturating_sub(top + 1));
    match tab {
        0 => draw_list(buf, place, &sets(state), state, pal),
        1 if place.width >= 90 && !found.is_empty() => draw_catalog(buf, place, &found, state, pal),
        1 => draw_list(buf, place, &models(&found, state), state, pal),
        _ => draw_list(buf, place, &providers(state), state, pal),
    }
    let word = if tab == 2 { "add its key" } else { "use" };
    let end = button(buf, inner.x + 1, foot, "⏎", word, true, pal);
    state.add_hit(Rect::new(inner.x + 1, foot, end - (inner.x + 1), 1), "models:use");
    let keys = [
        ("↑↓", pal.ink_bold()),
        (" move  ", pal.dim()),
        ("tab", pal.ink_bold()),
        (" sets · models · providers", pal.dim()),
    ];
    put_segs(buf, end + 2, foot, inner.right().saturating_sub(end + 2), &keys);
}

fn draw_list(buf: &mut Buffer, area: Rect, lines: &[Line], state: &mut AppState, pal: Palette) {
    if lines.is_empty() {
        put_str(buf, area.x + 3, area.y, area.width, "Nothing fits.", pal.dim());
        return;
    }
    state.selected = state.selected.min(lines.len() - 1);
    let view = usize::from(area.height).max(1);
    let first = (state.selected + 1).saturating_sub(view);
    let names = u16::min(44, area.width / 2);
    for (y, (index, line)) in (area.y..).zip(lines.iter().enumerate().skip(first).take(view)) {
        let picked = index == state.selected;
        if picked {
            select_row(buf, area.x + 1, y, area.width.saturating_sub(2), pal);
        }
        let ink = if picked { pal.ink_bold() } else { pal.ink() };
        put_str(buf, area.x + 3, y, names, &clip(&line.name, usize::from(names)), ink);
        let used = names + 5 + line.right.chars().count() as u16;
        let room = area.width.saturating_sub(used + 3);
        put_str(
            buf,
            area.x + 4 + names,
            y,
            room,
            &clip(&line.note, usize::from(room)),
            pal.dim(),
        );
        put_right(buf, area.right().saturating_sub(2), y, &[(&line.right, pal.dim())]);
        state.add_hit(
            Rect::new(area.x + 1, y, area.width - 2, 1),
            format!("models:row:{index}"),
        );
    }
    let metrics = ScrollMetrics {
        total: lines.len(),
        view,
        off: first,
    };
    scrollbar(buf, area.right() - 1, area.y, view as u16, metrics, pal);
}

/// Every model that fits, two lines each: what it costs and how much it can hold, as numbers and as gauges.
fn draw_catalog(buf: &mut Buffer, area: Rect, found: &[&ModelEntry], state: &mut AppState, pal: Palette) {
    const STEP: u16 = 3;
    state.selected = state.selected.min(found.len() - 1);
    let head = [("price for a million in, and out", pal.dim())];
    let (prices, holds) = (area.x + 48, area.x + 82);
    put_segs(buf, prices, area.y, 33, &head);
    put_str(buf, holds, area.y, 12, "context", pal.dim());
    let list = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(1));
    let view = usize::from((list.height + 1) / STEP).max(1);
    let first = (state.selected + 1).saturating_sub(view);
    let shown = found.iter().enumerate().skip(first).take(view);
    for ((index, entry), y) in shown.zip((list.y..).step_by(STEP.into())) {
        let picked = index == state.selected;
        let row = Rect::new(list.x + 1, y, list.width.saturating_sub(2), 2);
        if picked && pal.is_lit() {
            wash(buf, row, (Hue::Acc, 0.32), (Hue::Vio, 0.12), pal);
        } else if picked {
            select_row(buf, row.x, y, row.width, pal);
        }
        let ink = if picked { pal.ink_bold() } else { pal.text() };
        put_str(buf, area.x + 3, y, 42, &clip(&entry.id, 42), ink);
        let used = if entry.model_id() == state.view.model {
            "   in use"
        } else {
            ""
        };
        let from = [
            ("● ", pal.fg(pal.hue_color(provider_hue(&entry.provider)))),
            (entry.provider.as_str(), pal.dim()),
            (used, pal.acc()),
        ];
        put_segs(buf, area.x + 3, y + 1, 42, &from);
        match (entry.input_per_million, entry.output_per_million) {
            (Some(input), Some(output)) if !entry.local && output > 0.0 => {
                draw_price(buf, (prices, y), input, pal);
                draw_price(buf, (prices, y + 1), output, pal);
            }
            _ => {
                put_str(buf, prices, y, 30, &price(entry), pal.text());
            }
        }
        // Drawn by its root: small windows would vanish beside the largest.
        let share = (entry.context_window as f64 / 1_000_000.0).min(1.0).sqrt();
        let cells = area.right().saturating_sub(holds + 10).min(16);
        let line = gauge_with('━', share, usize::from(cells), &[Hue::Acc, Hue::Vio], pal);
        let end = put_segs(buf, holds, y, cells, &line);
        put_str(buf, end + 1, y, 7, &fmt_short(entry.context_window), pal.ink_bold());
        state.add_hit(row, format!("models:row:{index}"));
    }
    let metrics = ScrollMetrics {
        total: found.len(),
        view,
        off: first,
    };
    scrollbar(buf, area.right() - 1, list.y, list.height, metrics, pal);
}

/// One price as a line and a number. Ten dollars fill the line.
fn draw_price(buf: &mut Buffer, at: (u16, u16), dollars: f64, pal: Palette) {
    let line = gauge_with('━', dollars / 10.0, 18, &[Hue::Ok, Hue::Warn, Hue::Err], pal);
    let end = put_segs(buf, at.0, at.1, 18, &line);
    put_str(buf, end + 1, at.1, 9, &format!("${dollars:.2}"), pal.text());
}

fn sets(state: &AppState) -> Vec<Line> {
    let sets = state.catalog.sets().into_iter();
    sets.map(|set| Line {
        right: match &set.primary {
            Some(model) if *model == state.view.model => "in use".to_owned(),
            _ => String::new(),
        },
        note: set_note(&set),
        name: set.label,
    })
    .collect()
}

/// The model a set stands for, or what it needs to have one.
pub(super) fn set_note(set: &ModelSet) -> String {
    match &set.primary {
        Some(model) => format!("{}/{}", model.provider, model.id),
        None => "needs Ollama or LM Studio running".to_owned(),
    }
}

fn models(found: &[&ModelEntry], state: &AppState) -> Vec<Line> {
    let line = |entry: &&ModelEntry| Line {
        name: entry.id.clone(),
        note: entry.provider.clone(),
        right: if entry.model_id() == state.view.model {
            "in use".to_owned()
        } else {
            price(entry)
        },
    };
    found.iter().map(line).collect()
}

/// Per million tokens in and out. A price nobody told us is not made up.
fn price(entry: &ModelEntry) -> String {
    match (entry.input_per_million, entry.output_per_million) {
        _ if entry.local => "local, free".to_owned(),
        (Some(0.0), Some(0.0)) => "free".to_owned(),
        (Some(input), Some(output)) => format!("${input:.2} in · ${output:.2} out"),
        _ => "price not known".to_owned(),
    }
}

fn providers(state: &AppState) -> Vec<Line> {
    let line = |(name, how): (String, &str)| Line {
        name: provider_label(&name).to_owned(),
        note: how.to_owned(),
        right: String::new(),
    };
    state.providers().into_iter().map(line).collect()
}
