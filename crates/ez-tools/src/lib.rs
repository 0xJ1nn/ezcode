//! The tools a model can call: read, edit, write, shell, search, web and git, one module each.

mod project;
pub mod read;
pub mod tool;
pub mod write;

pub use read::ReadTool;
pub use tool::{Context, Tool};
pub use write::WriteTool;
