//! What every session opens with, on screen or without one.

use std::path::Path;

use ez_core::agents_md::{combine_agents_md, load_agents_md, user_instructions};
use ez_core::config::Config;
use ez_core::usage_log::{self, UsageRecord};
use ez_core::{EventBus, Session, SessionSetup, SessionStore};
use ez_protocol::ModelId;
use ez_skills::{Skill, find_skills, list_for_model, skill_folders};

/// Whether discovered `AGENTS.md` instructions go into the system prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Instructions {
    /// Include the project's and the user's instruction files.
    #[default]
    Include,
    /// Leave instruction files out for this run.
    Exclude,
}

/// Builds the built-in coding system prompt for `cwd`, appending the user's and the project's instructions.
pub fn build_system_prompt(cwd: &Path) -> String {
    build_system_prompt_with(cwd, Instructions::Include)
}

/// Builds the coding system prompt, with or without `AGENTS.md` instructions.
pub fn build_system_prompt_with(cwd: &Path, instructions: Instructions) -> String {
    let mut prompt = format!(
        "You are ez, a concise coding assistant working inside {}.\n\
         Use the provided tools (read, write, edit, search, git, web, shell) to inspect files, make targeted edits, and run tests to verify your changes before saying done.\n\
         For work with three or more steps, keep the todo list current with the todo tool.\n\
         Keep edits minimal, read files before modifying them, and never fabricate command output.",
        cwd.display()
    );
    if instructions == Instructions::Include {
        let agents = combine_agents_md(&load_agents_md(&user_instructions(), cwd));
        if !agents.trim().is_empty() {
            prompt.push_str("\n\n");
            prompt.push_str(agents.trim());
        }
    }
    let skills = list_for_model(&skills_for(cwd));
    if !skills.is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(&skills);
    }
    prompt
}

/// Appends the usage of the turn that just finished to the local usage log.
pub fn record_turn_usage(session: &mut Session) {
    let Some(usage) = session.take_turn_usage() else {
        return;
    };
    let record = UsageRecord::turn(
        &session.id,
        &session.model.provider,
        &session.model.id,
        usage,
        ez_core::clock::rfc3339_now(),
    );
    usage_log::record(&record);
}

/// The skills a session in `cwd` can open: the project's and the user's own.
pub fn skills_for(cwd: &Path) -> Vec<Skill> {
    let home = ez_models::home::home();
    let config = Config::user_path().and_then(|path| path.parent().map(Path::to_path_buf));
    find_skills(&skill_folders(cwd, home.as_deref(), config.as_deref()))
}

/// What a session in `cwd` opens with: the config's model and rules, and the project's instructions.
pub fn session_setup(id: String, cwd: &Path, cfg: &Config, bus: EventBus, log: Option<SessionStore>) -> SessionSetup {
    session_setup_with(id, cwd, cfg, bus, log, Instructions::Include)
}

/// What a session opens with, choosing whether it reads instruction files.
pub fn session_setup_with(
    id: String,
    cwd: &Path,
    cfg: &Config,
    bus: EventBus,
    log: Option<SessionStore>,
    instructions: Instructions,
) -> SessionSetup {
    SessionSetup {
        id,
        cwd: cwd.to_path_buf(),
        model: ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
        rules: cfg.permissions.clone(),
        effort: cfg.effort,
        system_prompt: match instructions {
            Instructions::Include => build_system_prompt(cwd),
            Instructions::Exclude => build_system_prompt_with(cwd, Instructions::Exclude),
        },
        bus,
        log,
    }
}
