//! The tools a model can call: read, edit, write, shell, search, web and git, one module each.

pub mod read;
pub mod tool;

pub use read::ReadTool;
pub use tool::{Context, Tool};
