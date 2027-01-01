//! The form under a provider of the model list: its fields, and what is known about the key that is typed.

use ez_protocol::KeyCheck;
use ratatui::style::Modifier;

use crate::kit::{Segs, spin_glyph, wrap_text};
use crate::store::AppState;
use crate::store::connect::{ConnectField, ConnectForm, KeyState};
use crate::theme::Palette;

/// One field, with the caret in the one that is open.
pub(super) fn field(name: ConnectField, state: &AppState, pal: Palette) -> Segs {
    let Some(form) = &state.connect else {
        return Segs::new();
    };
    let (label, hint, value) = match name {
        ConnectField::Name => ("name", "a short name", form.name.clone()),
        ConnectField::Address => ("address", "https://host/v1", form.address.clone()),
        ConnectField::Key => ("key", "paste it here", "•".repeat(state.login_input.chars().count())),
    };
    let is_open = form.field == name;
    let mut segs = vec![
        (
            format!("  {label:<9}"),
            if is_open { pal.acc_bold() } else { pal.dim() },
        ),
        (shown(&value), pal.ink()),
    ];
    if is_open {
        segs.push(("▌".to_owned(), pal.acc()));
    }
    if value.is_empty() {
        segs.push((hint.to_owned(), pal.dim()));
    }
    segs
}

/// The end of a value that is too long, because that is where the caret is.
fn shown(value: &str) -> String {
    const ROOM: usize = 48;
    let count = value.chars().count();
    value.chars().skip(count.saturating_sub(ROOM)).collect()
}

/// The server in an address, without the path and any name and password.
fn host(address: &str) -> Option<&str> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let whole = rest.split(['/', '\\', '?', '#']).next()?;
    let host = whole.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

/// One of the two lines under the fields: what was refused or said about the key, or where the key goes and
/// where to get one.
pub(super) fn about_key(line: usize, width: u16, state: &AppState, pal: Palette) -> Segs {
    let Some(form) = &state.connect else {
        return Segs::new();
    };
    let said = match &form.error {
        Some(reason) => Some((("✗ ".to_owned(), pal.err()), reason.clone())),
        None => said(form, state, pal),
    };
    if let Some((sign, words)) = said {
        let lines = wrap_text(&words, usize::from(width.saturating_sub(4)).max(8));
        let Some(words) = lines.get(line) else {
            return Segs::new();
        };
        let lead = if line == 0 { sign } else { ("  ".to_owned(), pal.text()) };
        return vec![("  ".to_owned(), pal.text()), lead, (words.clone(), pal.ink())];
    }
    let name = form.provider_name();
    if line == 0 {
        let words = if form.needs_address {
            "ez asks this address for its models. The key may stay empty.".to_owned()
        } else {
            let address = state.provider_address(&name);
            let place = address.as_deref().and_then(host).unwrap_or("this provider");
            format!("Kept in your system keychain, sent only to {place}, never shown again.")
        };
        return vec![(format!("  {words}"), pal.dim())];
    }
    if name == "openai" && !form.needs_address {
        return vec![
            ("  ChatGPT plan? Sign in with ".to_owned(), pal.dim()),
            ("^l".to_owned(), pal.acc_bold()),
            ("  ·  API key: ".to_owned(), pal.dim()),
            (
                "platform.openai.com".to_owned(),
                pal.cyan().add_modifier(Modifier::UNDERLINED),
            ),
            (" (".to_owned(), pal.dim()),
            ("^o".to_owned(), pal.ink_bold()),
            (")".to_owned(), pal.dim()),
        ];
    }
    let docs = state.docs_of(&name).filter(|_| !form.needs_address);
    let Some(place) = docs.as_deref().and_then(host) else {
        return Segs::new();
    };
    vec![
        ("  No key yet? ".to_owned(), pal.dim()),
        (place.to_owned(), pal.cyan().add_modifier(Modifier::UNDERLINED)),
        (" opens with ".to_owned(), pal.dim()),
        ("^o".to_owned(), pal.ink_bold()),
    ]
}

/// What the provider said about the typed key, or nothing while nobody asked it.
fn said(form: &ConnectForm, state: &AppState, pal: Palette) -> Option<((String, ratatui::style::Style), String)> {
    let title = state.provider_title(&form.provider_name());
    let known = match &form.key {
        KeyState::Typed => return None,
        KeyState::Asked { .. } => {
            let sign = (format!("{} ", spin_glyph(state.motion, state.tick_ms)), pal.acc());
            return Some((sign, format!("Asking {title}")));
        }
        KeyState::Said(known) => known,
    };
    let (sign, words) = match known {
        KeyCheck::Works => (("✓ ", pal.ok()), "The key works. Press ⏎ to save it.".to_owned()),
        KeyCheck::Refused(status) => {
            let words = format!("{title} refused this key ({status}). Paste it again.");
            (("✗ ", pal.err()), words)
        }
        KeyCheck::Open => {
            let words = format!("{title} answers without a key too, so your first message will tell if it works.");
            (("○ ", pal.line()), words)
        }
        KeyCheck::Unknown(why) => {
            let words = format!("Could not ask {title}: {why}. Press ⏎ to save it anyway.");
            (("○ ", pal.line()), words)
        }
    };
    Some(((sign.0.to_owned(), sign.1), words))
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
