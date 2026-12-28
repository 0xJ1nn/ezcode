//! Lets a model use the browser that is on this computer: open pages, read them, click, write and take pictures.
//!
//! It is an MCP server, so any tool that speaks MCP can use it. It starts Chrome or Chromium without a window and with
//! an empty profile, talks to it over two pipes, and leaves nothing behind.

mod address;
mod browser;
mod chrome;
#[cfg_attr(unix, path = "keeper_unix.rs")]
#[cfg_attr(windows, path = "keeper_windows.rs")]
mod keeper;
mod keys;
mod numbers;
mod outline;
mod pipe;
mod reading;
mod serve;
mod tabs;
mod tools;

pub use address::Files;
#[cfg(windows)]
pub use keeper::keep;
pub use serve::serve;
pub use tools::Options;
