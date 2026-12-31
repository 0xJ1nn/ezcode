//! The hooks of a folder as a window shows them, and what it can ask about them.

use serde::{Deserialize, Serialize};

use crate::hooks::Hooks;

/// What a window wants to know or do about the hooks of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HooksAsk {
    /// List them.
    List,
    /// Say yes to these hooks of the project, as the window has shown them.
    Allow(Hooks),
    /// Take the yes back.
    Forget,
}

/// The hooks of a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HooksHere {
    /// The user's own. They need no yes.
    pub own: Hooks,
    /// Those the project brings, when it has any.
    pub project: Option<ProjectHooks>,
    /// What went wrong with the project's, or with the user's answer to them.
    pub problem: Option<String>,
}

/// The hooks a project brings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectHooks {
    /// What they are.
    pub hooks: Hooks,
    /// Whether they run.
    pub answer: HooksAnswer,
}

/// What the user has said to the hooks of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HooksAnswer {
    /// Yes, to these.
    Yes,
    /// Nothing yet.
    None,
    /// Yes, to others than these.
    ToOthers,
}
