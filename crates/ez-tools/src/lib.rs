//! The tools a model can call: read, edit, write, shell, search, web and git, one module each.

pub mod edit;
pub mod git;
mod html_md;
mod project;
pub mod read;
pub mod search;
#[cfg(unix)]
pub mod shell;
mod shell_output;
#[cfg(unix)]
mod shell_output;
#[cfg(unix)]
mod terminal_text;
pub mod tool;
pub mod web;
pub mod write;

pub use edit::EditTool;
pub use git::GitTool;
pub use read::ReadTool;
pub use search::SearchTool;
#[cfg(unix)]
pub use shell::ShellTool;
pub use tool::{Context, Tool};
pub use web::WebTool;
pub use write::WriteTool;
