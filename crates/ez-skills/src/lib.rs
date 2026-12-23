//! Finds skills written for any tool, tells a model about them, and opens the one it needs.

mod find;
mod head;
mod list;
mod tool;

pub use find::{Skill, find_skills, skill_folders};
pub use head::{Head, split as split_head};
pub use list::list_for_model;
pub use tool::SkillTool;
