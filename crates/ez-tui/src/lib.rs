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
