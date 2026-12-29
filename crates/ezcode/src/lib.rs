//! The desktop app: a native window onto the running sessions.

#![forbid(unsafe_code)]

mod answer;
mod app;
mod appearance;
mod background;
mod board;
mod cards;
mod commit;
mod conversation;
mod diff;
mod dots;
mod effort;
mod facts;
mod find;
mod home;
mod icons;
mod live;
mod look;
mod menu;
mod offers;
mod over;
mod panel;
mod parts;
mod pictures;
mod prompt;
mod review;
mod server;
pub mod session;
mod sheet;
mod shell;
mod shine;
mod sidebar;
mod start;
mod steps;
mod style;
mod tale;
mod times;
mod trouble;
mod window;
mod words;

pub use app::{Scene, app};
pub use background::{Background, TEXTURES, Texture};
pub use board::{Board, Size, Widget};
pub use diff::Diff;
pub use facts::Facts;
pub use look::Theme;
pub use menu::Menu;
pub use offers::Offer;
pub use over::Over;
pub use panel::View;
pub use start::run;
pub use style::{Accent, Behind, Scale, Spacing, Style};
pub use tale::Tale;
pub use window::Window;
