//! Connecting a provider: the searchable list, its side pane and the form.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::screens::connect::{draw_login_list, draw_side, selected_row};
use crate::screens::header::{draw_header, draw_keys};
use crate::store::AppState;
use crate::store::connect::{ConnectField, ProviderList};
use crate::theme::Palette;

const ADD: &str = "key:addkey";

/// Renders the Login and provider credential screen.
pub fn draw_login(buf: &mut Buffer, area: Rect, state: &mut AppState, pal: Palette) {
    draw_header(buf, area, state, pal);
    let keys = if let Some(form) = &state.connect {
        let word = if form.field == ConnectField::Key {
            "save"
        } else {
            "next"
        };
        let leave = if form.is_at_first_field() { "cancel" } else { "back" };
        [("⏎", word, ADD), ("esc", leave, "key:back"), ("", "", "")]
    } else {
        [
            ("↑↓", "move", "key:move"),
            ("⏎", "add key", ADD),
            ("esc", "back", "key:back"),
        ]
    };
    draw_keys(buf, area, &keys, state, pal);
    let page = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    let open = state.connect.is_some();
    // Side by side where there is room, else the picked one under the list.
    let (list, side) = if page.width < 100 {
        let side = if open {
            page.height.saturating_sub(7).max(8)
        } else {
            8.min(page.height / 2)
        }
        .min(page.height);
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
    draw_login_list(buf, list, state, pal);
    let picked = selected_row(state, ProviderList::Login);
    draw_side(buf, side, picked.as_ref(), state, pal);
}
