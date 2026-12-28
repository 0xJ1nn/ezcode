//! The desktop app: a native window onto the running sessions.

mod background;
mod conversation;
mod dots;
mod icons;
mod look;
mod parts;
mod prompt;
pub mod session;
mod sheet;
mod shine;
mod sidebar;
mod window;

pub use background::{Background, TEXTURES, Texture};
pub use look::Theme;
pub use window::{Scene, Window, app};
