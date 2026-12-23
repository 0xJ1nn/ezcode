//! The full-screen terminal UI: transcript, stage, dialogs, mouse and keys.

pub mod app;
pub mod commands;
pub mod input;
pub mod kit;
pub mod layout;
pub mod markdown;
pub mod modes;
pub mod preferences;
pub mod prompt;
pub mod screens;
pub mod store;
pub mod styles;
pub mod theme;

pub use app::{TuiBridge, run_tui_with_bridge};
pub use store::{AppState, Screen, SessionAction, Standing, TranscriptItem, UiAction, UiUpdate};

/// Renders one frame of `state` into an offscreen buffer (used by benchmarks and tests).
pub fn render_offscreen(state: &mut AppState, width: u16, height: u16) -> usize {
    let area = ratatui::layout::Rect::new(0, 0, width, height);
    let mut buf = ratatui::buffer::Buffer::empty(area);
    screens::render(&mut buf, area, state);
    buf.content.len()
}
