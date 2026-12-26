//! The tools a model can call: read, edit, write, shell, search, web, git and todo, one module each.

#[cfg_attr(not(unix), path = "command_run_windows.rs")]
mod command_run;
pub mod diff;
pub mod edit;
pub mod environment;
pub mod git;
mod html_md;
#[cfg(unix)]
mod process_group;
mod project;
pub mod project_files;
pub mod read;
pub mod search;
pub mod shell;
mod shell_output;
pub mod sites;
mod terminal_text;
pub mod todo_tool;
pub mod tool;
pub mod web;
#[cfg(windows)]
mod win_tree;
pub mod write;

pub use edit::EditTool;
pub use environment::Environment;
pub use git::GitTool;
pub use read::ReadTool;
pub use search::SearchTool;
pub use shell::ShellTool;
pub use sites::Sites;
pub use todo_tool::TodoTool;
pub use tool::{ClosedFiles, Context, Tool};
pub use web::{NO_CLIENT, WebTool};
pub use write::WriteTool;
