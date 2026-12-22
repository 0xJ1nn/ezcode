//! The model picker: ready-made sets, every model, and the providers.

use ez_models::{Catalog, ModelEntry};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{ScrollMetrics, button, clip, put_right, put_segs, put_str, scrollbar, select_row};
use crate::screens::dialogs::center_dialog;
use crate::screens::session::draw_behind;
use crate::store::AppState;
use crate::theme::Palette;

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
    let inner = center_dialog(buf, area, 108, 28, &title, pal);
    let mut x = inner.x + 1;
    for (index, label) in TABS.iter().enumerate() {
        let text = format!(" {label} ");
        let style = if index == tab { pal.ink_rev() } else { pal.dim() };
        let end = put_str(buf, x, inner.y, 14, &text, style);
        state.add_hit(Rect::new(x, inner.y, end - x, 1), format!("models:tab:{index}"));
        x = end + 1;
    }
    let lines = match tab {
        0 => sets(state),
        1 => models(state),
        _ => providers(state),
    };
    let mut top = inner.y + 2;
    if tab == 1 {
        let hint = if state.query.is_empty() { "type to search" } else { "" };
        let count = format!("  {} found", lines.len());
        let search = [
            ("▕ ", pal.line()),
            (state.query.as_str(), pal.ink_bold()),
            ("▌", pal.acc()),
            (hint, pal.dim()),
            (" ▏", pal.line()),
            (&count, pal.dim()),
        ];
        put_segs(buf, inner.x + 1, top, inner.width.saturating_sub(2), &search);
        top += 2;
    }
    let foot = inner.bottom().saturating_sub(2);
    draw_list(
        buf,
        Rect::new(inner.x, top, inner.width, foot.saturating_sub(top + 1)),
        &lines,
        state,
        pal,
    );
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
        let on = |style: Style| if picked { style.bg(pal.s2) } else { style };
        if picked {
            select_row(buf, area.x + 1, y, area.width.saturating_sub(2), pal);
        }
        let ink = if picked { pal.ink_bold() } else { pal.ink() };
        put_str(
            buf,
            area.x + 3,
            y,
            names,
            &clip(&line.name, usize::from(names)),
            on(ink),
        );
        let used = names + 5 + line.right.chars().count() as u16;
        let room = area.width.saturating_sub(used + 3);
        put_str(
            buf,
            area.x + 4 + names,
            y,
            room,
            &clip(&line.note, usize::from(room)),
            on(pal.dim()),
        );
        put_right(buf, area.right().saturating_sub(2), y, &[(&line.right, on(pal.dim()))]);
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

fn sets(state: &AppState) -> Vec<Line> {
    Catalog::default_sets()
        .into_iter()
        .map(|set| Line {
            right: if set.primary == state.view.model { "in use" } else { "" }.to_owned(),
            note: format!("{}/{}", set.primary.provider, set.primary.id),
            name: set.label,
        })
        .collect()
}

fn models(state: &AppState) -> Vec<Line> {
    let line = |entry: &&ModelEntry| Line {
        name: entry.id.clone(),
        note: entry.provider.clone(),
        right: if entry.model_id() == state.view.model {
            "in use".to_owned()
        } else {
            price(entry)
        },
    };
    state.models_found().iter().map(line).collect()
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
        name,
        note: how.to_owned(),
        right: String::new(),
    };
    state.providers().into_iter().map(line).collect()
}
