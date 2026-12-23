//! Top-level screen dispatcher rendering any `Screen` into a ratatui buffer.

pub mod context;
pub mod dialogs;
pub mod dialogs_sessions;
pub mod diff;
mod diff_rows_view;
mod drawn;
mod find;
pub mod header;
pub mod help;
pub mod home_column;
pub mod home_intro;
mod inspector;
pub mod login;
pub mod models;
mod queue_dock;
pub mod rewind;
pub mod session;
mod session_rows;
pub mod settings;
pub mod setup_doctor;
pub mod tools;
pub mod transcript_approval;
mod transcript_items;
pub mod transcript_view;

pub use drawn::DrawnItems;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fill, toast};
use crate::store::{AppState, Screen};
use crate::theme::Palette;

/// Renders the active `state.screen` into `buf` and refreshes `state.hits`.
pub fn render(buf: &mut Buffer, area: Rect, state: &mut AppState) {
    state.hits.clear();
    state.viewport_width = area.width;
    state.viewport_height = area.height;
    let pal = Palette::for_look(state.look);
    fill(buf, area, pal.canvas());
    match state.screen {
        Screen::Intro => home_intro::draw_intro(buf, area, state, pal),
        Screen::QuickStart => home_intro::draw_quickstart(buf, area, state, pal),
        Screen::Onboarding => home_intro::draw_onboarding(buf, area, state, pal),
        Screen::Home => home_intro::draw_home(buf, area, state, pal),
        Screen::Session => session::draw_session(buf, area, state, pal),
        Screen::Palette => dialogs::draw_palette(buf, area, state, pal),
        Screen::Models => models::draw_models(buf, area, state, pal),
        Screen::Login => login::draw_login(buf, area, state, pal),
        Screen::Sessions => dialogs_sessions::draw_sessions(buf, area, state, pal),
        Screen::Rewind => rewind::draw_rewind(buf, area, state, pal),
        Screen::Diff => diff::draw_diff(buf, area, state, pal),
        Screen::Usage => tools::draw_usage(buf, area, state, pal),
        Screen::Context => context::draw_context(buf, area, state, pal),
        Screen::Settings => settings::draw_settings(buf, area, state, pal),
        Screen::Loaders => tools::draw_loaders(buf, area, state, pal),
        Screen::Keys => help::draw_help(buf, area, state, pal),
        Screen::Doctor => setup_doctor::draw_doctor(buf, area, state, pal),
        Screen::ExitRecap => setup_doctor::draw_exit_recap(buf, area, state, pal),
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
