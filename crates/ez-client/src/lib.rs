//! How a window finds the background server, starts it and talks to it, and reads what sessions say.

#![forbid(unsafe_code)]

mod call;
#[cfg_attr(unix, path = "connect_unix.rs")]
#[cfg_attr(windows, path = "connect_windows.rs")]
mod connect;
mod link;
mod place;
pub mod reading;

pub use call::{call, greet, read};
pub use connect::Stream;
pub use link::{Heard, HostHere, Link, Tell};
pub use place::{Place, Program};
