//! Setup: the question at the left and the object at the right, under each other in a tall narrow window, and
//! the question alone in a small one.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{button, put_right, put_segs, put_str, wrap_text};
use crate::screens::header::{draw_ground, draw_keys};
use crate::screens::object::draw_object;
use crate::screens::setup_key;
use crate::screens::setup_steps::{draw_look, draw_model, draw_permissions, draw_provider, draw_ready};
use crate::store::AppState;
use crate::store::setup::Step;
use crate::theme::Palette;

/// The least width with room for the object beside the question.
const WIDE: u16 = 100;
/// The least height with room for the object above the question.
const TALL: u16 = 34;
/// The rows the answers need before there is room for a word about the question.
const ANSWERS: usize = 5;

const fn name(step: Step) -> &'static str {
    match step {
        Step::Look => "Look",
        Step::Provider => "Provider",
        Step::Model => "Model",
        Step::Permissions => "Permissions",
        Step::Ready => "Ready",
    }
}

/// What the step asks, and a word about it.
fn question(step: Step, state: &AppState) -> (String, String) {
    if let Some(form) = &state.connect {
        return setup_key::question(form, state);
    }
    let (title, about) = match step {
        Step::Look => ("Make it yours", "Pick a look. The whole screen changes as you move."),
        Step::Provider => (
            "Connect a provider",
            "ez looked for keys and local servers first. Pick one, or add a key.",
        ),
        Step::Model => {
            let provider = state.pick.provider.as_deref().unwrap_or_default();
            let about = format!(
                "Only what {} serves. Switch any time with /models.",
                state.provider_title(provider)
            );
            return ("Pick a model".to_owned(), about);
        }
        Step::Permissions => (
            "What may ez do on its own?",
            "New sessions start this way. shift+tab changes it while you work.",
        ),
        Step::Ready => ("Ready", "Everything here can be changed later in Settings."),
    };
    (title.to_owned(), about.to_owned())
}

/// Renders the step of setup that is open.
pub fn draw_onboarding(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    state.tab = state.tab.min(Step::ALL.len() - 1);
    let step = Step::at(state.tab);
    let next = match (&state.connect, step) {
        (Some(form), _) => setup_key::next_word(form),
        (None, Step::Ready) => "open ez",
        (None, Step::Look | Step::Provider | Step::Model | Step::Permissions) => "next",
    };
    draw_steps(buf, area, state.tab, pal);
    let leave = if state.tab == 0 { "leave" } else { "back" };
    let keys = [
        ("↑↓", "choose", "key:choose"),
        ("⏎", next, "key:next"),
        ("esc", leave, "key:step:back"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    let (x, mut y, width) = draw_scene(buf, area, state, pal);
    let (title, about) = question(step, state);
    let foot = area.bottom() - 3;
    put_str(buf, x, y, width, &title, pal.ink_bold());
    y += 2;
    let about = wrap_text(&about, usize::from(width));
    if usize::from((foot - 1).saturating_sub(y)) > about.len() + ANSWERS {
        for line in &about {
            put_str(buf, x, y, width, line, pal.dim());
            y += 1;
        }
        y += 1;
    }
    let body = Rect::new(x, y, width, (foot - 1).saturating_sub(y));
    if body.height > 0 {
        match step {
            Step::Provider if state.connect.is_some() => setup_key::draw_form(buf, body, state, pal),
            Step::Look => draw_look(buf, body, state, pal),
            Step::Provider => draw_provider(buf, body, state, pal),
            Step::Model => draw_model(buf, body, state, pal),
            Step::Permissions => draw_permissions(buf, body, state, pal),
            Step::Ready => draw_ready(buf, body, state, pal),
        }
    }
    draw_footer(buf, (x, foot), (step, next), state, pal);
}

/// Draws the object where there is room for it, and returns where the question goes: its corner and width.
fn draw_scene(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) -> (u16, u16, u16) {
    let (width, height) = (area.width, area.height);
    if width >= WIDE {
        let column = (width * 27 / 50).min(66);
        let beside = Rect::new(
            area.x + column + 8,
            area.y + 2,
            width - column - 11,
            height.saturating_sub(4),
        );
        draw_object(buf, beside, state, pal);
        return (
            area.x + 5,
            area.y + (height.saturating_sub(24) / 2).max(3).min(height / 4),
            column,
        );
    }
    let (x, column) = (area.x + 3, width.saturating_sub(6));
    if height < TALL {
        return (x, area.y + 2, column);
    }
    let rows = (height - 24).min(14);
    draw_object(buf, Rect::new(area.x, area.y + 2, width, rows), state, pal);
    (x, area.y + 3 + rows, column)
}

/// The name, and where in the steps this is.
fn draw_steps(buf: &mut Buffer, area: Rect, at: usize, pal: Palette) {
    draw_ground(buf, area, pal);
    let brand = [("›", pal.acc_bold()), ("ez", pal.ink_bold()), (" setup", pal.dim())];
    put_segs(buf, area.x + 1, area.y, 12, &brand);
    let mut steps = Vec::new();
    for (index, step) in Step::ALL.iter().enumerate() {
        let (sign, style) = match index.cmp(&at) {
            std::cmp::Ordering::Less => ("✓ ", pal.ok()),
            std::cmp::Ordering::Equal => ("● ", pal.acc()),
            std::cmp::Ordering::Greater => ("○ ", pal.line()),
        };
        steps.push((sign.to_owned(), style));
        if area.width >= 76 {
            let style = if index == at { pal.ink_bold() } else { pal.dim() };
            steps.push((format!("{}  ", name(*step)), style));
        }
    }
    steps.push((format!("{} of {}", at + 1, Step::ALL.len()), pal.dim()));
    let len: usize = steps.iter().map(|(text, _)| crate::prompt::wrap::cells(text)).sum();
    if len + 12 < usize::from(area.width) {
        put_right(buf, area.right() - 1, area.y, &steps);
    }
}

/// The button that goes on, the one that goes back, and the one that leaves the step as it is.
fn draw_footer(buf: &mut Buffer, at: (u16, u16), (step, next): (Step, &str), state: &mut AppState, pal: Palette) {
    let (mut x, y) = at;
    let buttons = [
        (true, "⏎", next, "key:next"),
        (step != Step::Look, "esc", "back", "key:step:back"),
        (step != Step::Ready, "tab", "skip", "key:skip"),
    ];
    for (_, key, word, hit) in buttons.into_iter().filter(|(shown, ..)| *shown) {
        let first = hit == "key:next";
        let end = button(buf, x, y, key, word, first, pal);
        state.add_hit(Rect::new(x, y, end - x, 1), hit);
        // The others end with a space of their own.
        x = end + u16::from(first);
    }
}
