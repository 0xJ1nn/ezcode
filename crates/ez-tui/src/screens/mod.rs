//! Top-level screen dispatcher rendering any `Screen` into a ratatui buffer.

pub mod connect;
pub mod context;
mod context_parts;
pub mod dialogs;
pub mod dialogs_sessions;
pub mod diff;
mod diff_rows_view;
pub mod doctor;
mod drawn;
mod find;
pub mod header;
pub mod help;
pub mod home_column;
pub mod home_intro;
mod home_scene;
mod inspector;
pub mod login;
pub mod models;
pub mod onboarding;
mod queue_dock;
pub mod quit;
pub mod recap;
pub mod rewind;
mod scroll_page;
pub mod session;
mod session_rows;
pub mod settings;
pub mod tools;
pub mod transcript_approval;
mod transcript_items;
pub mod transcript_view;
pub mod usage;
mod usage_compact;

pub use drawn::DrawnItems;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fill, put_str, toast};
use crate::store::{AppState, Screen};
use crate::theme::Palette;

/// Whether a page has the least room it can be drawn in. A session and Home show what they can in any.
const fn fits(area: Rect, screen: Screen) -> bool {
    matches!(screen, Screen::Session | Screen::Home) || (area.width >= 20 && area.height >= 8)
}

/// Renders the active `state.screen` into `buf` and refreshes `state.hits`.
pub fn render(buf: &mut Buffer, area: Rect, state: &mut AppState) {
    state.hits.clear();
    state.viewport_width = area.width;
    state.viewport_height = area.height;
    if area.is_empty() {
        return;
    }
    let pal = Palette::for_look(state.look);
    fill(buf, area, pal.canvas());
    if !fits(area, state.screen) {
        put_str(
            buf,
            area.x,
            area.y,
            area.width,
            "›ez  this page needs a larger window",
            pal.dim(),
        );
    } else {
        match state.screen {
            Screen::Intro => home_intro::draw_intro(buf, area, state, pal),
            Screen::QuickStart => home_intro::draw_quickstart(buf, area, state, pal),
            Screen::Onboarding => onboarding::draw_onboarding(buf, area, state, pal),
            Screen::Home => home_intro::draw_home(buf, area, state, pal),
            Screen::Session => session::draw_session(buf, area, state, pal),
            Screen::Palette => dialogs::draw_palette(buf, area, state, pal),
            Screen::Models => models::draw_models(buf, area, state, pal),
            Screen::Login => login::draw_login(buf, area, state, pal),
            Screen::Sessions => dialogs_sessions::draw_sessions(buf, area, state, pal),
            Screen::Rewind => rewind::draw_rewind(buf, area, state, pal),
            Screen::Diff => diff::draw_diff(buf, area, state, pal),
            Screen::Usage => usage::draw_usage(buf, area, state, pal),
            Screen::Context => context::draw_context(buf, area, state, pal),
            Screen::Settings => settings::draw_settings(buf, area, state, pal),
            Screen::Loaders => tools::draw_loaders(buf, area, state, pal),
            Screen::Keys => help::draw_help(buf, area, state, pal),
            Screen::Doctor => doctor::draw_doctor(buf, area, state, pal),
            Screen::Quit => quit::draw_quit(buf, area, state, pal),
            Screen::ExitRecap => recap::draw_exit_recap(buf, area, state, pal),
        }
        if let Some((msg, sub, is_err)) = state.toast.clone() {
            let (mark, style) = if is_err {
                ("✗ ", pal.err())
            } else {
                ("✓ ", pal.ok())
            };
            toast(buf, area, mark, style, &msg, sub.as_deref(), pal);
        }
    }
    clear_hidden(buf);
}

/// Takes hidden or reordering characters out of every cell of a finished frame.
fn clear_hidden(buf: &mut Buffer) {
    for cell in &mut buf.content {
        if !cell.symbol().chars().any(ez_core::is_hidden) {
            continue;
        }
        let symbol: String = cell.symbol().chars().filter(|ch| !ez_core::is_hidden(*ch)).collect();
        if symbol.is_empty() {
            cell.set_symbol(" ");
        } else {
            cell.set_symbol(&symbol);
        }
    }
}
