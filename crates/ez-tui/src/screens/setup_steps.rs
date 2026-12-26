//! What each step of setup has to pick from.

use ez_core::Look;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{pad, put_segs};
use crate::modes;
use crate::screens::pick_list::{context, draw_lines, draw_search, draw_table_head, model_count, put_row};
use crate::store::AppState;
use crate::store::picks::{Line, PickRow, rows};
use crate::store::setup::LOOKS;
use crate::theme::{Palette, look_label};

/// Rows that must be left for a part of the list to stand apart from the one before it.
const APART: usize = 9;

const fn about_look(look: Look) -> &'static str {
    match look {
        Look::Void => "the default",
        Look::Paper => "the same on white",
        Look::Mono => "colour only on the marks",
        Look::Term16 => "your terminal's own palette",
    }
}

/// The looks, with a line of work under them where there is room.
pub(super) fn draw_look(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let looks = LOOKS.map(|look| (look_label(look), about_look(look)));
    draw_choices(buf, area, &looks, 14, state, pal);
    if area.height < 12 {
        return;
    }
    let you = [("› ", pal.acc_bold()), ("add billing webhooks", pal.ink())];
    put_segs(buf, area.x, area.y + 9, area.width, &you);
    let edit = [
        ("● ", pal.acc()),
        ("edit ", pal.ink_bold()),
        ("billing/webhooks.ts", pal.cyan()),
        ("  +18", pal.ok()),
        (" −4", pal.err()),
    ];
    put_segs(buf, area.x, area.y + 10, area.width, &edit);
}

/// What ez may do without asking.
pub(super) fn draw_permissions(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let choices: Vec<(&str, &str)> = state.setup_modes().iter().map(|mode| (mode.name, mode.note)).collect();
    draw_choices(buf, area, &choices, 8, state, pal);
}

/// A few choices, one row apart where there is room.
fn draw_choices(
    buf: &mut Buffer,
    area: Rect,
    choices: &[(&str, &str)],
    column: usize,
    state: &mut AppState,
    pal: Palette,
) {
    state.selected = state.selected.min(choices.len().saturating_sub(1));
    let gap = if usize::from(area.height) >= choices.len() * 2 - 1 {
        2
    } else {
        1
    };
    for ((index, (name, about)), y) in choices.iter().enumerate().zip((area.y..area.bottom()).step_by(gap)) {
        let picked = index == state.selected;
        let left = vec![
            if picked {
                ("● ".to_owned(), pal.acc())
            } else {
                ("○ ".to_owned(), pal.line())
            },
            (pad(name, column), if picked { pal.ink_bold() } else { pal.text() }),
            ((*about).to_owned(), pal.dim()),
        ];
        let row = Rect::new(area.x, y, area.width, 1);
        put_row(
            buf,
            row,
            (&left, &Vec::new()),
            (picked, format!("setup:{index}")),
            state,
            pal,
        );
    }
}

/// The providers that are ready, those that want a key, and the way to all others.
pub(super) fn draw_provider(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let lines = state.pick_lines();
    if !state.pick.all && state.query.is_empty() {
        draw_lines(buf, area, &thinned(lines, area.height), "setup", state, pal);
        return;
    }
    let found = rows(&lines).filter(|row| matches!(row, PickRow::Provider(_))).count();
    let note = if state.query.is_empty() {
        format!("{found} providers")
    } else {
        format!("{found} found")
    };
    draw_search(buf, Rect { height: 1, ..area }, &note, state, pal);
    draw_lines(buf, below(area, 2), &lines, "setup", state, pal);
}

/// The lines without the gaps there is no room for.
fn thinned(lines: Vec<Line>, height: u16) -> Vec<Line> {
    let mut kept = Vec::new();
    for line in lines {
        if line != Line::Gap || usize::from(height).saturating_sub(kept.len()) > APART {
            kept.push(line);
        }
    }
    kept
}

/// The models of the provider that was picked.
pub(super) fn draw_model(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let lines = state.pick_lines();
    let found = rows(&lines).filter(|row| matches!(row, PickRow::Model(_))).count();
    let note = match &state.pick.provider {
        Some(provider) if state.query.is_empty() => model_count(provider, state),
        _ => format!("{found} found"),
    };
    draw_search(buf, Rect { height: 1, ..area }, &note, state, pal);
    let mut list = below(area, 2);
    if found > 0 && list.height > 1 {
        draw_table_head(buf, Rect { height: 1, ..list }, pal);
        list = below(list, 1);
    }
    draw_lines(buf, list, &lines, "setup", state, pal);
}

fn below(area: Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height);
    Rect::new(area.x, area.y + rows, area.width, area.height - rows)
}

/// What was picked, and what to do first.
pub(super) fn draw_ready(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let model = &state.view.model;
    let (provider, is_there) = if model.provider.is_empty() {
        ("none yet".to_owned(), false)
    } else {
        (
            state.provider_title(&model.provider),
            state.connected().contains(&model.provider),
        )
    };
    let holds = state.catalog.get(model).map(|entry| context(entry.context_window));
    let holds = holds
        .filter(|size| !size.is_empty())
        .map(|size| format!("{size} context"));
    let mode = modes::spec(state.default_mode);
    // "edits freely, asks to leave the sandbox" is told in the step before; here its last part is enough.
    let asks = mode.note.rsplit(", ").next().unwrap_or(mode.note);
    let lines = [
        (true, "look", look_label(state.look).to_owned(), String::new()),
        (
            is_there,
            "provider",
            provider,
            if is_there { "connected" } else { "add one with /login" }.to_owned(),
        ),
        (
            !model.id.is_empty(),
            "model",
            state.model_name().to_owned(),
            holds.unwrap_or_else(|| {
                if model.id.is_empty() {
                    "pick one with /models"
                } else {
                    ""
                }
                .to_owned()
            }),
        ),
        (true, "permissions", mode.name.to_owned(), asks.to_owned()),
    ];
    for ((is_done, what, value, note), y) in lines.into_iter().zip(area.y..area.bottom()) {
        let sign = if is_done {
            ("✓ ".to_owned(), pal.ok())
        } else {
            ("○ ".to_owned(), pal.line())
        };
        let words = [
            sign,
            (pad(what, 14), pal.dim()),
            (value, pal.ink()),
            (format!("  {note}"), pal.dim()),
        ];
        put_segs(buf, area.x, y, area.width, &words);
    }
    if area.height > 6 {
        let words = [
            ("Try  ", pal.dim()),
            ("\"explain this repo\"", pal.ink()),
            ("  or  ", pal.dim()),
            ("/", pal.ink_bold()),
            (" for commands", pal.dim()),
        ];
        put_segs(buf, area.x, area.y + 6, area.width, &words);
    }
}
