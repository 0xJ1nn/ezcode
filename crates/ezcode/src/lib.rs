//! The desktop app: a native window onto the running sessions.

#![forbid(unsafe_code)]

mod answer;
mod app;
mod background;
mod conversation;
mod dots;
mod effort;
mod home;
mod icons;
mod live;
mod look;
mod menu;
mod offers;
mod parts;
mod prompt;
mod server;
pub mod session;
mod sheet;
mod shine;
mod sidebar;
mod start;
mod steps;
mod tale;
mod times;
mod window;
mod words;

pub use app::{Scene, app};
pub use background::{Background, TEXTURES, Texture};
pub use look::Theme;
pub use menu::Menu;
pub use offers::Offer;
pub use start::run;
pub use tale::Tale;
pub use window::Window;
