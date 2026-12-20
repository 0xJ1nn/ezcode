//! The tools a model can call: read, edit, write, shell, search, web and git, one module each.

pub mod edit;
mod project;
pub mod read;
pub mod search;
#[cfg(unix)]
pub mod shell;
#[cfg(unix)]
mod shell_output;
#[cfg(unix)]
mod terminal_text;
pub mod tool;
pub mod write;

pub use edit::EditTool;
pub use read::ReadTool;
pub use search::SearchTool;
#[cfg(unix)]
pub use shell::ShellTool;
pub use tool::{Context, Tool};
pub use write::WriteTool;
