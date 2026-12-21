//! Theme palettes and terminal capability detection.

pub mod detect;
pub mod looks;

pub use detect::Capabilities;
pub use looks::{Hue, Palette, look_label};
