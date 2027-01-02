//! The tools a model can call: read, edit, write, shell, search, web, git and todo, one module each.

mod command_run;
#[cfg_attr(unix, path = "command_session_unix.rs")]
#[cfg_attr(windows, path = "command_session_windows.rs")]
mod command_session;
pub mod commits;
pub mod diff;
pub mod edit;
mod edit_match;
mod exit;
pub mod find_tools;
pub mod git;
mod html_md;
pub mod jobs;
pub mod jobs_tool;
pub mod outside;
pub mod piped;
pub mod plan_tool;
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
mod web_search;
#[cfg(windows)]
mod win_tree;
pub mod write;

pub use edit::EditTool;
pub use git::GitTool;
pub use jobs::JobStore;
pub use jobs_tool::JobsTool;
pub use outside::{NameTaken, OutsideTool, OutsideTools};
pub use piped::{Ended, Piped, PipedJob};
pub use plan_tool::PlanTool;
pub use read::ReadTool;
pub use search::SearchTool;
pub use shell::ShellTool;
pub use sites::Sites;
pub use todo_tool::TodoTool;
pub use tool::{ClosedFiles, Context, Tool};
pub use web::{NO_CLIENT, WebTool};
pub use write::WriteTool;
