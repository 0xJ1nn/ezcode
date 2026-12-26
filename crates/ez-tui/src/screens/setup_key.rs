//! Adding a key in setup, or a server with an address of its own.

use ez_models::KeyCheck;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{Segs, put_segs, put_str, search_field, spin_glyph, wrap_text};
use crate::prompt::wrap::cells;
use crate::screens::pick_list::model_count;
use crate::store::AppState;
use crate::store::connect::{ConnectField, ConnectForm, KeyState};
use crate::theme::Palette;

/// What Enter does in the field that is open.
pub(super) fn next_word(form: &ConnectForm) -> &'static str {
    match form.field {
        ConnectField::Key => "save",
        ConnectField::Name | ConnectField::Address => "next",
    }
}

/// What the form asks for, and a word about it.
pub(super) fn question(form: &ConnectForm, state: &AppState) -> (String, String) {
    if form.needs_address {
        let title = match &form.provider {
            Some(name) => format!("Where does {} answer?", state.provider_title(name)),
            None => "Add another server".to_owned(),
        };
        let about = "Any address that speaks the OpenAI format. ez asks it for its models. The key may stay empty.";
        return (title, about.to_owned());
    }
    let name = form.provider_name();
    let place = state
        .provider_address(&name)
        .as_deref()
        .and_then(host)
        .map(str::to_owned);
    let about = format!(
        "It is kept in your system keychain, sent only to {}, and never shown again.",
        place.unwrap_or_else(|| "this provider".to_owned())
    );
    (format!("Paste your {} key", state.provider_title(&name)), about)
}

/// The server in an address, without the path and any name and password.
pub(super) fn host(address: &str) -> Option<&str> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let whole = rest.split(['/', '\\', '?', '#']).next()?;
    let host = whole.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

/// Draws the fields, what is known about the key, and where to get one.
pub(super) fn draw_form(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let Some(form) = state.connect.clone() else {
        return;
    };
    let mut y = area.y;
    let fields = form.fields();
    for field in &fields {
        if y >= area.bottom() {
            return;
        }
        let (label, hint, value) = match field {
            ConnectField::Name => ("name", "a short name", form.name.clone()),
            ConnectField::Address => ("address", "https://host/v1", form.address.clone()),
            ConnectField::Key => ("key", "paste the key", "•".repeat(state.login_input.chars().count())),
        };
        let mut row = Rect::new(area.x, y, area.width.min(58), 1);
        if fields.len() > 1 {
            put_str(buf, area.x, y, 9, label, pal.dim());
            row = Rect::new(area.x + 9, y, area.width.saturating_sub(9).min(49), 1);
        }
        if *field == form.field {
            search_field(buf, row, &value, hint, pal);
        } else {
            put_str(buf, row.x + 1, y, row.width.saturating_sub(1), &value, pal.ink());
        }
        y += if fields.len() > 1 { 1 } else { 2 };
    }
    y += u16::from(fields.len() > 1);
    let said = match &form.error {
        Some(reason) => Some((("✗ ".to_owned(), pal.err()), reason.clone(), String::new())),
        None => about_key(&form, state, pal),
    };
    if let Some((sign, words, more)) = said {
        y = draw_said(
            buf,
            Rect::new(area.x, y, area.width, area.bottom().saturating_sub(y)),
            sign,
            &words,
            &more,
            pal,
        );
    }
    y = y.max(area.y + 4).max(y + 1);
    draw_docs(
        buf,
        Rect::new(area.x, y, area.width, 1),
        area.bottom(),
        &form,
        state,
        pal,
    );
}

type Sign = (String, ratatui::style::Style);

/// What the provider said about the typed key, or what is known until it has.
fn about_key(form: &ConnectForm, state: &AppState, pal: Palette) -> Option<(Sign, String, String)> {
    let name = form.provider_name();
    let title = state.provider_title(&name);
    let known = match &form.key {
        KeyState::Typed => return None,
        KeyState::Asked { .. } => {
            let sign = (format!("{} ", spin_glyph(state.motion, state.tick_ms)), pal.acc());
            return Some((sign, format!("Asking {title}"), String::new()));
        }
        KeyState::Said(known) => known,
    };
    let (ok, open, bad) = (("✓ ", pal.ok()), ("○ ", pal.line()), ("✗ ", pal.err()));
    let (sign, words, more) = match known {
        KeyCheck::Works => {
            let models = model_count(&name, state);
            let more = if models.is_empty() {
                models
            } else {
                format!(" · {models}")
            };
            (ok, "The key works".to_owned(), more)
        }
        KeyCheck::Refused(status) => {
            let words = format!("{title} refused this key ({status}). Paste it again.");
            (bad, words, String::new())
        }
        KeyCheck::Open => {
            let words = format!("{title} answers without a key too, so your first message will tell if it works.");
            (open, words, String::new())
        }
        KeyCheck::Unknown(why) => {
            let words = format!("Could not ask {title}: {why}. Press ⏎ to save it anyway.");
            (open, words, String::new())
        }
    };
    Some(((sign.0.to_owned(), sign.1), words, more))
}

/// Draws a sign and what it is about, and returns the row after it.
fn draw_said(buf: &mut Buffer, area: Rect, sign: Sign, words: &str, more: &str, pal: Palette) -> u16 {
    let mut y = area.y;
    for (index, line) in wrap_text(words, usize::from(area.width.saturating_sub(2)))
        .iter()
        .enumerate()
    {
        if y >= area.bottom() {
            break;
        }
        if index == 0 {
            put_str(buf, area.x, y, 2, &sign.0, sign.1);
        }
        let segs: Segs = vec![(line.clone(), pal.ink()), (more.to_owned(), pal.dim())];
        put_segs(buf, area.x + 2, y, area.width.saturating_sub(2), &segs);
        y += 1;
    }
    y
}

/// Where this provider gives out keys.
fn draw_docs(buf: &mut Buffer, row: Rect, bottom: u16, form: &ConnectForm, state: &mut AppState, pal: Palette) {
    let docs = state.docs_of(&form.provider_name());
    let Some(place) = docs
        .as_deref()
        .and_then(host)
        .filter(|_| row.y < bottom && !form.needs_address)
    else {
        return;
    };
    let link = pal.cyan().add_modifier(Modifier::UNDERLINED);
    let words = [
        ("No key yet? ", pal.dim()),
        (place, link),
        (" opens with ", pal.dim()),
        ("^o", pal.ink_bold()),
    ];
    let len = words.iter().map(|(text, _)| cells(text)).sum::<usize>() as u16;
    put_segs(buf, row.x, row.y, row.width, &words);
    state.add_hit(Rect::new(row.x, row.y, len.min(row.width), 1), "key:docs");
}

#[cfg(test)]
mod tests {
    use super::host;

    #[test]
    fn only_the_server_of_an_address_is_shown() {
        assert_eq!(host("https://user:secret@api.acme.dev/v1?a=b"), Some("api.acme.dev"));
        assert_eq!(host("http://127.0.0.1:8080"), Some("127.0.0.1:8080"));
        assert_eq!(host(r"https://real.example\@shown.example/v1"), Some("real.example"));
        assert_eq!(host("https:///v1"), None);
    }
}
