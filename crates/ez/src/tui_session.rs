//! What every session opens with, on screen or without one.

use std::path::Path;

use ez_core::agents_md::{combine_agents_md, load_agents_md, user_instructions};
use ez_core::config::Config;
use ez_core::{EventBus, SessionSetup, SessionStore};
use ez_protocol::ModelId;

/// Builds the built-in coding system prompt for `cwd`, appending the user's and the project's instructions.
pub fn build_system_prompt(cwd: &Path) -> String {
    let mut prompt = format!(
        "You are ez, a concise coding assistant working inside {}.\n\
         Use the provided tools (read, write, edit, search, git, web, shell) to inspect files, make targeted edits, and run tests to verify your changes before saying done.\n\
         For work with three or more steps, keep the todo list current with the todo tool.\n\
         Keep edits minimal, read files before modifying them, and never fabricate command output.",
        cwd.display()
    );
    let agents = combine_agents_md(&load_agents_md(&user_instructions(), cwd));
    if !agents.trim().is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(agents.trim());
    }
    prompt
}

/// What a session in `cwd` opens with: the config's model and rules, and the project's instructions.
pub fn session_setup(id: String, cwd: &Path, cfg: &Config, bus: EventBus, log: Option<SessionStore>) -> SessionSetup {
    SessionSetup {
        id,
        cwd: cwd.to_path_buf(),
        model: ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
        rules: cfg.permissions.clone(),
        effort: cfg.effort,
        system_prompt: build_system_prompt(cwd),
        bus,
        log,
    }
}
