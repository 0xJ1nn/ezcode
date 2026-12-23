//! Theme palettes and terminal capability detection.

pub mod detect;
pub mod light;
pub mod looks;

pub use detect::Capabilities;
pub use light::{mix, ramp};
pub use looks::{Hue, Palette, look_label};
