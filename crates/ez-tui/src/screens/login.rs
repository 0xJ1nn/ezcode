//! Adding a provider's key. It goes to the system's keychain and is never shown again.

use ez_models::local_address;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, button, field, put_right, put_segs, put_str, select_row, wash, wrap_text};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

const ADD: &str = "key:addkey";

/// The colour a provider goes by, in every list.
pub(super) fn provider_hue(name: &str) -> Hue {
    match name {
        "anthropic" => Hue::Warn,
        "openai" | "ollama" => Hue::Ok,
        "openrouter" => Hue::Rose,
        "zhipu" => Hue::Acc,
        "deepseek" | "google" => Hue::Cyan,
        "moonshot" | "mistral" => Hue::Vio,
        _ => Hue::Acc,
    }
}

/// How a provider is called on screen.
pub(crate) fn provider_label(name: &str) -> &str {
    if name == "lmstudio" { "lm studio" } else { name }
}

/// What the last check of the setup says about a provider's key. `None` when it was not looked at.
fn has_key(state: &AppState, provider: &str) -> Option<bool> {
    let check = state
        .doctor_rows
        .iter()
        .find(|(group, name, ..)| group == "models" && name == provider);
    check.map(|(_, _, status, _)| *status == "pass")
}

/// Renders the Login and provider credential screen.
pub fn draw_login(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = [
        ("↑↓", "move", "key:move"),
        ("⏎", "add key", ADD),
        ("esc", "back", "key:back"),
    ];
    draw_keys(buf, area, &keys, state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let providers = state.providers();
    state.selected = state.selected.min(providers.len() - 1);
    // Side by side where there is room, else the picked one under the list.
    let (list, side) = if page.width < 100 {
        let side = 8.min(page.height / 2);
        let list = Rect {
            height: page.height - side,
            ..page
        };
        (list, Rect::new(page.x, list.bottom(), page.width, side))
    } else {
        let list = Rect {
            width: (page.width * 12 / 25).min(64),
            ..page
        };
        (
            list,
            Rect::new(list.right(), page.y, page.width - list.width, page.height),
        )
    };
    draw_providers(buf, list, &providers, state, pal);
    let (name, how) = &providers[state.selected];
    draw_picked(buf, side, (name, how), state, pal);
}

fn draw_providers(buf: &mut Buffer, area: Rect, providers: &[(String, &str)], state: &mut AppState, pal: Palette) {
    let ready = providers
        .iter()
        .filter(|(name, _)| has_key(state, name) == Some(true))
        .count();
    let ready = format!(" {ready} ready");
    let title = [("providers", pal.ink_bold()), (ready.as_str(), pal.dim())];
    let inner = Pane::new(Hue::Cyan, &title).draw(buf, area, pal);
    let count = providers.len() as u16;
    let step = [3, 2].into_iter().find(|step| count * step < inner.height).unwrap_or(1);
    let top = inner.y + u16::from(step > 1);
    for ((index, (name, how)), y) in providers
        .iter()
        .enumerate()
        .zip((top..inner.bottom()).step_by(step.into()))
    {
        let picked = index == state.selected;
        let row = Rect::new(inner.x, y, inner.width, step.min(2));
        let hue = provider_hue(name);
        if picked && step > 1 && pal.is_lit() {
            wash(buf, row, (hue, 0.34), (Hue::Vio, 0.12), pal);
        } else if picked {
            select_row(buf, inner.x, y, inner.width, pal);
        }
        let has = has_key(state, name);
        let (dot, dot_style) = if has == Some(true) || local_address(name).is_some() {
            ("● ", pal.fg(pal.hue_color(hue)))
        } else {
            ("○ ", pal.line())
        };
        let ink = if picked { pal.ink_bold() } else { pal.text() };
        put_segs(
            buf,
            inner.x + 1,
            y,
            24,
            &[(dot, dot_style), (provider_label(name), ink)],
        );
        let (word, word_style) = match has {
            Some(true) => ("ready", pal.ok()),
            Some(false) => ("no key", pal.dim()),
            None => ("", pal.dim()),
        };
        put_right(buf, inner.right() - 1, y, &[(word, word_style)]);
        if step > 1 {
            put_str(buf, inner.x + 3, y + 1, inner.width.saturating_sub(4), how, pal.dim());
        }
        state.add_hit(row, format!("login:row:{index}"));
    }
}

fn draw_picked(buf: &mut Buffer, area: Rect, (name, how): (&str, &str), state: &mut AppState, pal: Palette) {
    let title = [(provider_label(name), pal.ink_bold())];
    let right = [(how, pal.dim())];
    let pane = Pane::new(provider_hue(name), &title).right(&right);
    let inner = pane.draw(buf, area, pal);
    let width = inner.width.saturating_sub(2);
    let local = local_address(name).is_some();
    let about = match name {
        "ollama" => "Runs on this computer. Start it with ollama serve, and pick one of its models.",
        "lmstudio" => "Runs on this computer. Start its server in LM Studio, and pick one of its models.",
        _ => {
            "Paste an API key. It is kept in your system's keychain, sent only to this provider, and never shown again."
        }
    };
    let mut y = inner.y + u16::from(inner.height > 7);
    for line in wrap_text(about, usize::from(width)) {
        put_str(buf, inner.x + 1, y, width, &line, pal.text());
        y += 1;
    }
    if local || y + 1 >= inner.bottom() {
        return;
    }
    y += 1;
    if state.login_editing {
        let dots = "•".repeat(state.login_input.chars().count());
        let row = Rect::new(inner.x + 1, y, width.min(56), 1);
        field(buf, row, &dots, "paste the key", pal);
        if y + 2 < inner.bottom() {
            let words = [
                ("⏎", pal.ink_bold()),
                (" save   ", pal.dim()),
                ("esc", pal.ink_bold()),
                (" cancel", pal.dim()),
            ];
            put_segs(buf, inner.x + 1, y + 2, width, &words);
        }
        return;
    }
    let word = if has_key(state, name) == Some(true) {
        "replace the key"
    } else {
        "add a key"
    };
    let end = button(buf, inner.x + 1, y, "⏎", word, true, pal);
    state.add_hit(Rect::new(inner.x + 1, y, end - inner.x - 1, 1), ADD);
}
