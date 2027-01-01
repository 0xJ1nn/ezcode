//! What a window tells the server about itself, and what the server says about its sessions.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::action::{SessionAction, UiAction};
use crate::config::Config;
use crate::environment::Environment;

/// What a window starts from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Start {
    /// The config this run uses, flags included.
    pub cfg: Config,
    /// The config as the files have it.
    pub saved: Config,
    /// The folder new sessions work in.
    pub cwd: PathBuf,
    /// The variables its sessions' commands start with.
    pub env: Environment,
    /// Whether it opens what was left in its folder.
    pub opens_left: bool,
    /// Whether sessions started from this window skip `AGENTS.md` instructions.
    #[serde(default)]
    pub no_agents_md: bool,
    /// Whether the server reads the config files of `cwd` for it, in place of `cfg` and `saved`.
    #[serde(default)]
    pub reads_files: bool,
}

impl Start {
    /// Takes in what an action changes for the sessions started after it.
    pub fn follow(&mut self, action: &UiAction) {
        // The next session starts with the model picked last, but always in the mode of the config:
        // working without questions is chosen for one session, not for all that follow.
        if let UiAction::Session(_, SessionAction::SwitchModel(model)) = action {
            if self.cfg.provider != model.provider {
                self.cfg.base_url = None;
                self.cfg.context_window = None;
            }
            self.cfg.provider = model.provider.clone();
            self.cfg.model = model.id.clone();
        } else if let UiAction::Save(settings) = action {
            for setting in settings {
                self.cfg.apply(setting.clone());
            }
        }
    }
}

/// Whether a session the server holds works or waits, as every window hears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doing {
    /// Its id.
    pub id: String,
    /// Whether it waits for an answer.
    pub asks: bool,
    /// Whether a turn or a command runs.
    pub at_work: bool,
}

/// What one session is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatus {
    /// Its id.
    pub id: String,
    /// The start of its first message.
    pub title: String,
    /// The folder it works in.
    pub cwd: PathBuf,
    /// Whether it waits for an answer.
    pub asks: bool,
    /// Whether a turn or a command runs.
    pub at_work: bool,
}
