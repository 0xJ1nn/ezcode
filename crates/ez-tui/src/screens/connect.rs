//! The provider list and the connect form, shared by /login and setup.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{Pane, button, field, put_right, put_str, select_row, wrap_text};
use crate::store::AppState;
use crate::store::connect::{ConnectField, ProviderList, ProviderRow, provider_label};
use crate::theme::{Hue, Palette};

const ADD: &str = "key:addkey";
const KEYCHAIN: &str =
    "Paste an API key. It is kept in your system's keychain, sent only to this provider, and never shown again.";
const LOCAL: &str = "Runs on this computer. No key is needed.";

/// Draws the provider list pane of the login screen.
pub(crate) fn draw_login_list(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    let rows = state.provider_rows(ProviderList::Login);
    if rows.is_empty() {
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    let title = [("providers", pal.ink_bold())];
    let inner = Pane::new(Hue::Cyan, &title).draw(buf, area, pal);
    draw_search(buf, inner, &rows, state, pal);
    let top = inner.y + 2;
    let place = Rect::new(inner.x, top, inner.width, inner.bottom().saturating_sub(top));
    draw_rows(buf, place, &rows, "login:row", state, pal);
}

/// Draws the Provider step of setup, or its form while one is open.
pub(crate) fn draw_setup_provider(buf: &mut Buffer, at: (u16, u16, u16, u16), state: &mut AppState, pal: Palette) {
    let (left, y, width, foot) = at;
    if state.connect.is_some() {
        let place = Rect::new(left, y, width, foot.saturating_sub(y));
        draw_fields(buf, place, state, pal);
        return;
    }
    let rows = state.provider_rows(ProviderList::Setup);
    if rows.is_empty() {
        return;
    }
    state.selected = state.selected.min(rows.len() - 1);
    let inner = Rect::new(left, y, width, foot.saturating_sub(y));
    draw_search(buf, inner, &rows, state, pal);
    let top = y + 2;
    let place = Rect::new(left - 2, top, width, foot.saturating_sub(top + 1));
    draw_rows(buf, place, &rows, "setup", state, pal);
}

/// Draws the search field and how many providers fit it.
fn draw_search(buf: &mut Buffer, area: Rect, rows: &[ProviderRow], state: &AppState, pal: Palette) {
    let row = Rect::new(area.x, area.y, 44.min(area.width), 1);
    field(buf, row, &state.query, "type to search", pal);
    let found = rows
        .iter()
        .filter(|row| matches!(row, ProviderRow::Provider(_)))
        .count();
    put_str(buf, row.right() + 2, row.y, 20, &format!("{found} found"), pal.dim());
}

/// Draws the rows of a provider list, keeping the picked one in view.
fn draw_rows(buf: &mut Buffer, area: Rect, rows: &[ProviderRow], hit: &str, state: &mut AppState, pal: Palette) {
    let view = usize::from(area.height).max(1);
    let first = (state.selected + 1).saturating_sub(view);
    for (y, (index, row)) in (area.y..).zip(rows.iter().enumerate().skip(first).take(view)) {
        let picked = index == state.selected;
        if picked {
            select_row(buf, area.x, y, area.width, pal);
        }
        let (name, status) = match row {
            ProviderRow::Later => ("Later".to_owned(), None),
            ProviderRow::NewServer => ("another server…".to_owned(), None),
            ProviderRow::Provider(name) => (provider_label(name).to_owned(), state.provider_status(name)),
        };
        let ink = if picked { pal.ink_bold() } else { pal.text() };
        put_str(buf, area.x + 2, y, area.width.saturating_sub(4), &name, ink);
        if let Some(word) = status {
            put_right(buf, area.right().saturating_sub(1), y, &[(word, pal.dim())]);
        }
        state.add_hit(Rect::new(area.x, y, area.width, 1), format!("{hit}:{index}"));
    }
}

/// Draws the side pane of the login screen or the Provider step of setup.
pub(crate) fn draw_side(buf: &mut Buffer, area: Rect, row: Option<&ProviderRow>, state: &mut AppState, pal: Palette) {
    let form = state.connect.as_ref();
    let title = match (form, row) {
        (Some(form), _) => form
            .provider
            .as_deref()
            .map_or_else(|| "another server".to_owned(), |name| provider_label(name).to_owned()),
        (None, Some(ProviderRow::NewServer)) => "another server".to_owned(),
        (None, Some(ProviderRow::Later)) => "later".to_owned(),
        (None, Some(ProviderRow::Provider(name))) => provider_label(name).to_owned(),
        (None, None) => "providers".to_owned(),
    };
    let title = [(title.as_str(), pal.ink_bold())];
    let inner = Pane::new(Hue::Cyan, &title).draw(buf, area, pal);
    if inner.width < 4 || inner.height == 0 {
        return;
    }
    let width = inner.width.saturating_sub(2);
    let y = inner.y + u16::from(inner.height > 7);
    if form.is_some() {
        if state.screen == crate::store::Screen::Onboarding {
            let about = "Enter each field in turn. Esc goes back one field.";
            let _ = draw_text(buf, inner.x + 1, y, width, inner.bottom(), about, pal);
            return;
        }
        let place = Rect::new(inner.x + 1, y, width, inner.bottom().saturating_sub(y));
        draw_fields(buf, place, state, pal);
        return;
    }
    match row {
        Some(ProviderRow::NewServer) => {
            let about = "Add a server with its own name and address. ez saves the address in your config and asks the server for its models.";
            let _ = draw_text(buf, inner.x + 1, y, width, inner.bottom(), about, pal);
        }
        Some(ProviderRow::Later) => {
            let about = "Pick a provider and a model any time with /login and /models.";
            let _ = draw_text(buf, inner.x + 1, y, width, inner.bottom(), about, pal);
        }
        Some(ProviderRow::Provider(name)) => {
            draw_provider_side(buf, inner, y, width, name, state, pal);
        }
        _ => {}
    }
}

fn draw_provider_side(
    buf: &mut Buffer,
    inner: Rect,
    y: u16,
    width: u16,
    name: &str,
    state: &mut AppState,
    pal: Palette,
) {
    let local = state.provider_is_local(name);
    let about = if local { LOCAL } else { KEYCHAIN };
    let mut y = draw_text(buf, inner.x + 1, y, width, inner.bottom(), about, pal);
    if y >= inner.bottom() {
        return;
    }
    let address = state
        .provider_address(name)
        .unwrap_or_else(|| "No address known".to_owned());
    let line = format!("address  {}", without_login(&address));
    put_str(buf, inner.x + 1, y, width, &line, pal.dim());
    y += 2;
    if state.takes_no_key(name) || y >= inner.bottom() {
        return;
    }
    let word = if state.has_key(name) == Some(true) {
        "replace the key"
    } else {
        "add a key"
    };
    let end = button(buf, inner.x + 1, y, "⏎", word, true, pal);
    state.add_hit(Rect::new(inner.x + 1, y, end - inner.x - 1, 1), ADD);
}

/// An address without the name and password it may hold.
fn without_login(address: &str) -> String {
    let (scheme, rest) = address.split_once("://").unwrap_or(("", address));
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let from = rest[..host_end].rfind('@').map_or(0, |at| at + 1);
    let gap = if scheme.is_empty() { "" } else { "://" };
    format!("{scheme}{gap}{}", &rest[from..])
}

fn draw_text(buf: &mut Buffer, x: u16, mut y: u16, width: u16, bottom: u16, text: &str, pal: Palette) -> u16 {
    for line in wrap_text(text, usize::from(width)) {
        if y >= bottom {
            break;
        }
        put_str(buf, x, y, width, &line, pal.text());
        y += 1;
    }
    y
}

/// The fields of the connect form.
fn draw_fields(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) {
    let Some(form) = state.connect.as_ref() else {
        return;
    };
    let mut y = area.y;
    for field_name in form.fields() {
        if y + 1 >= area.bottom() {
            break;
        }
        let (label, hint, value) = match field_name {
            ConnectField::Name => ("name", "server name", form.name.clone()),
            ConnectField::Address => ("address", "https://host/v1", form.address.clone()),
            ConnectField::Key => ("key", "paste the key", "•".repeat(state.login_input.chars().count())),
        };
        put_str(buf, area.x, y, area.width, label, pal.dim());
        y += 1;
        let row = Rect::new(area.x, y, area.width.min(64), 1);
        if form.field == field_name {
            field(buf, row, &value, hint, pal);
        } else {
            put_str(buf, area.x + 2, y, area.width.saturating_sub(3), &value, pal.ink());
        }
        y += 1;
    }
    if let Some(reason) = &form.error
        && y < area.bottom()
    {
        for line in wrap_text(reason, usize::from(area.width)) {
            if y >= area.bottom() {
                break;
            }
            put_str(buf, area.x, y, area.width, &line, pal.err());
            y += 1;
        }
    }
}

/// The row that is picked, which the side pane is about.
pub(crate) fn selected_row(state: &AppState, list: ProviderList) -> Option<ProviderRow> {
    let rows = state.provider_rows(list);
    if rows.is_empty() {
        return None;
    }
    let index = state.selected.min(rows.len() - 1);
    rows.get(index).cloned()
}
