//! Rewind: the turns in one list, and under the picked one what going back to it would do.

use ez_protocol::{FileEffect, RewindPoint};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::Segs;
use crate::screens::diff::path_end;
use crate::screens::sheet::{Item, Sheet, draw_items};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// The files that are named under a turn.
const FILES: usize = 8;

/// Draws the list over the session.
pub fn draw_rewind(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let points = &state.view.rewind_points;
    let mut items = Vec::new();
    if points.len() < 2 {
        let words = "Nothing to rewind yet. Each turn becomes a point you can go back to.";
        items.push(Item::Text(vec![(words.to_owned(), pal.dim())], Segs::new()));
    } else {
        state.selected = state.selected.min(points.len() - 1);
        for (index, point) in points.iter().rev().enumerate() {
            let words = if point.turn == 0 {
                "before the first message"
            } else {
                &point.label
            };
            let left = vec![(format!("{:<4}", point.turn), pal.dim()), (words.to_owned(), pal.ink())];
            let here = if index == 0 { "you are here" } else { "" };
            items.push(Item::Row(
                left,
                vec![(here.to_owned(), pal.acc())],
                format!("rewind:{index}"),
            ));
            if index == state.selected && index > 0 {
                items.extend(effect(point, index, pal));
            }
        }
    }
    let sheet = Sheet {
        title: "rewind",
        hue: Hue::Warn,
        width: 92,
        ask: None,
        note: "",
        keys: &[("⏎", "go back to this turn", "rewind:go"), ("↑↓", "move", "")],
    };
    let list = sheet.open(buf, area, items.len(), state, pal);
    draw_items(buf, list, &items, state, pal);
}

/// What going back would do to the files and the chat.
fn effect(point: &RewindPoint, turns: usize, pal: Palette) -> Vec<Item> {
    let line = |segs: Segs| {
        let mut words = vec![("      ".to_owned(), pal.text())];
        words.extend(segs);
        Item::Under(words)
    };
    let mut items = Vec::new();
    for (path, effect) in point.files.iter().take(FILES) {
        let (word, style) = match effect {
            FileEffect::Undone { added, removed } => (format!("+{added} −{removed} undone"), pal.dim()),
            FileEffect::Removed => ("removed".to_owned(), pal.err()),
            FileEffect::Kept => ("stays, changed outside ez".to_owned(), pal.warn()),
        };
        items.push(line(vec![
            (format!("{}  ", path_end(path, 44)), pal.cyan()),
            (word, style),
        ]));
    }
    if point.files.len() > FILES {
        items.push(line(vec![(
            format!("and {} more files", point.files.len() - FILES),
            pal.dim(),
        )]));
    }
    let turns = if turns == 1 {
        "1 turn is".to_owned()
    } else {
        format!("{turns} turns are")
    };
    items.push(line(vec![(format!("{turns} hidden and kept in history"), pal.dim())]));
    items.push(line(vec![(
        "files git ignores and files outside the project stay".to_owned(),
        pal.dim(),
    )]));
    items
}
