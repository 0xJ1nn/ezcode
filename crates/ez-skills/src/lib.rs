//! Finds skills written for any tool and the user's commands, tells a model about them, opens the one it needs, and installs them from
//! repositories.

mod commands;
mod find;
mod head;
mod install;
mod list;
mod source;
mod tool;

pub use commands::{command_files, command_name, find_all, split_command};
pub use find::{Skill, find_skills, project_folders, skill_folders};
pub use install::{InstallError, Installed, Origin, files_of};
pub use list::list_for_model;
pub use source::{Address, Checkout};
pub use tool::SkillTool;
