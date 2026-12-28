//! Finds skills written for any tool and the user's commands, tells a model about them, and opens the one it needs.

mod commands;
mod find;
mod head;
mod list;
mod tool;

pub use commands::{command_files, command_name, find_all, split_command};
pub use find::{Skill, find_skills, project_folders, skill_folders};
pub use list::list_for_model;
pub use tool::SkillTool;
