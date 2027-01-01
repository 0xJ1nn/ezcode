//! Top-level screen dispatcher rendering any `Screen` into a ratatui buffer.

mod context_parts;
pub(crate) mod diff;
mod diff_rows_view;
mod drawn;
mod find;
pub mod header;
pub mod help;
pub mod home;
pub mod home_column;
mod home_scene;
pub mod models;
mod object;
pub mod onboarding;
mod pick_form;
mod pick_list;
mod queue_dock;
pub mod quit;
pub mod recap;
pub mod rewind;
pub mod session;
mod session_rows;
pub mod sessions;
pub mod settings;
mod sheet;
pub mod transcript_approval;
mod transcript_group;
mod transcript_items;
mod transcript_plan;
pub mod transcript_view;
pub mod usage;

pub use drawn::DrawnItems;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::kit::{fade, fill, put_str, toast};
use crate::store::glide::{Glide, Place, Way};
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
    let place = Place {
        screen: state.screen,
        session: state.view.id.clone(),
        size: (area.width, area.height),
    };
    state.glides.begin(state.tick_ms, state.motion, place);
    state.dialog = None;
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
            Screen::Onboarding => onboarding::draw_onboarding(buf, area, state, pal),
            Screen::Home => home::draw_home(buf, area, state, pal),
            Screen::Session => session::draw_session(buf, area, state, pal),
            Screen::Help => help::draw_help(buf, area, state, pal),
            Screen::Models => models::draw_models(buf, area, state, pal),
            Screen::Sessions => sessions::draw_sessions(buf, area, state, pal),
            Screen::Rewind => rewind::draw_rewind(buf, area, state, pal),
            Screen::Diff => diff::draw_diff(buf, area, state, pal),
            Screen::Usage => usage::draw_usage(buf, area, state, pal),
            Screen::Settings => settings::draw_settings(buf, area, state, pal),
            Screen::Quit => quit::draw_quit(buf, area, state, pal),
            Screen::ExitRecap => recap::draw_exit_recap(buf, area, state, pal),
        }
        if let Some((place, there)) = state.dialog {
            fade(buf, place, there, pal);
        }
        if let Some((msg, sub, is_err)) = state.toast.clone() {
            let (mark, style) = if is_err {
                ("✗ ", pal.err())
            } else {
                ("✓ ", pal.ok())
            };
            let place = toast(buf, area, mark, style, &msg, sub.as_deref(), pal);
            fade(buf, place, state.glides.to(Glide::Toast, Way::IN), pal);
            state.add_hit(place, "toast");
        }
    }
    state.glides.end();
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
