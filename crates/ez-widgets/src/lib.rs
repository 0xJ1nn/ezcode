//! Declarative form widgets, session auto-selection rules, and native picture primitives.

#![forbid(unsafe_code)]

pub mod manifest;
pub mod render;
pub mod select;

pub use manifest::{
    FormLook, LoadedWidget, WidgetError, WidgetManifest, WidgetPlace, WidgetShow, WidgetSource, load_widgets,
};
pub use render::{Picture, PicturePart, Tone, render_form};
pub use select::{SessionSignals, WidgetId, select_widgets};
