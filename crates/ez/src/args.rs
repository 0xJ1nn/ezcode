//! Command-line argument parsing for the `ez` binary (no extra parser dependency).

use std::path::PathBuf;

use ez_protocol::{Config, Effort, Look, ModelId, Motion, PermissionMode};

use crate::mcp_sign_in::Browser;
use crate::output::HELP_GENERAL;

/// Top-level command chosen by the user on the command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CliAction {
    /// Launch the full-screen terminal UI (default when no subcommand or prompt flag is passed).
    #[default]
    Tui,
    /// Print `ez <version>` and exit 0.
    Version,
    /// Print this help text and exit 0.
    Help(&'static str),
    /// Run a single prompt headlessly and print the reply text.
    Print(String),
    /// Run a single prompt headlessly and stream JSONL `ez-protocol` events.
    Json(String),
    /// Print local token usage as JSON.
    Usage,
    /// Run terminal and environment diagnostics.
    Doctor,
    /// Install the newest release.
    Update,
    /// Launch the guided setup UI.
    Setup,
    /// Bring the slash commands of other coding tools over.
    Import {
        /// Only list them.
        dry_run: bool,
    },
    /// Print the generated JSON Schema for `config.jsonc`.
    Schema,
    /// See to the background server.
    Server(ServerAction),
    /// Pair a phone over the opt-in remote WebSocket listener, list paired devices, or revoke one.
    Pair(PairAction),
    /// See to the MCP servers of this folder.
    Mcp(McpAction),
    /// See to the hooks of this folder.
    Hooks(HooksAction),
    /// Serve the browser of this computer to a model, as an MCP server.
    Browser(ez_browser::Options),
    /// Keep the browser `ez browser` works with: run this program with this folder as its profile.
    #[cfg(windows)]
    KeepBrowser(std::path::PathBuf, std::path::PathBuf),
    /// See to the skills of the user.
    Skills(SkillsAction),
    /// Sign in or out of a model provider subscription.
    Auth(AuthAction),
    /// Serve an editor through the Agent Client Protocol.
    Acp,
    /// Open setup for an editor, and end with it.
    SetupForEditor,
}

/// What to do about provider subscription sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthAction {
    /// Sign in to a provider.
    Login {
        /// Provider name (for example `openai` or `google`).
        provider: String,
        /// Whether to open the browser or only print the URL.
        browser: Browser,
    },
    /// Clear saved OAuth tokens for a provider.
    Logout(String),
}

/// What to do about skills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillsAction {
    /// Print them all.
    List,
    /// Install some of a repository: its address, then their names.
    Add(Vec<String>),
    /// Bring those named up to date, or all when none is named.
    Update(Vec<String>),
    /// Delete those named.
    Remove(Vec<String>),
}

/// What to do about hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HooksAction {
    /// Print them all.
    List,
    /// Show those of the project and take the user's yes to them.
    Allow,
    /// Take that yes back.
    Forget,
}

/// What to do about MCP servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpAction {
    /// Print them all.
    List,
    /// Show one and take the user's yes to it.
    Allow(String),
    /// Take that yes back.
    Forget(String),
    /// Sign in to one in the browser.
    Login {
        /// Its name.
        name: String,
        /// Who opens the browser.
        browser: Browser,
    },
    /// Sign out of one.
    Logout(String),
}

/// What to do about the background server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    /// Print what it is doing.
    Status,
    /// End it.
    Stop,
    /// Be the server. `ez` starts itself this way; `ez server --help` lists it too.
    Run,
}

/// What to do about remote phone pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairAction {
    /// Open the opt-in remote listener and issue a single-use pairing code and URI.
    Start {
        /// Optional local TCP bind address (`ip:port`).
        bind: Option<String>,
        /// Optional host written into the `ezcode://pair` URI.
        host: Option<String>,
    },
    /// List paired mobile devices.
    List,
    /// Revoke one paired device immediately.
    Revoke(String),
}

/// Parsed CLI options and chosen action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    /// Selected action.
    pub action: CliAction,
    /// Optional working folder override.
    pub cwd: Option<PathBuf>,
    /// Optional model override: `provider/id`, or an id of the configured provider.
    pub model: Option<String>,
    /// Optional address override for this run's model provider.
    pub base_url: Option<String>,
    /// Optional environment variable name for this run's model provider key.
    pub key_env: Option<String>,
    /// Optional permission mode override.
    pub mode: Option<PermissionMode>,
    /// Optional override of how hard the model thinks.
    pub effort: Option<Effort>,
    /// Optional look override.
    pub look: Option<Look>,
    /// Optional motion override.
    pub motion: Option<Motion>,
    /// Disable terminal mouse capture.
    pub no_mouse: bool,
    /// Allow trusted actions once during headless `-p` / `--json` runs, and import without a question.
    pub yes: bool,
    /// Approve trusted tool actions without asking in headless runs.
    pub auto_approve: bool,
    /// A message the app sends as soon as it is open.
    pub message: Option<String>,
    /// Optional session id to resume.
    pub resume: Option<String>,
    /// Continue the most recent session for the working folder.
    pub resume_latest: bool,
    /// Do not save the headless session log.
    pub no_session: bool,
    /// Do not load AGENTS.md instructions.
    pub no_agents_md: bool,
    /// Print usage as JSON.
    pub usage_json: bool,
    /// Number of days for `usage`.
    pub usage_days: Option<u32>,
}

mod acp;
mod browser;
mod login;
mod options;
mod pair;
mod parse;
mod prompt;
mod values;

pub use parse::parse_args;

/// Prints concise usage help.
pub fn help_text() -> &'static str {
    HELP_GENERAL
}

/// Applies this run's flags to the loaded configuration.
pub(crate) fn apply_overrides(cfg: &mut Config, args: &CliArgs, resumed: Option<&ModelId>) {
    if let Some(model_str) = &args.model {
        if let Some((provider, id)) = model_str.split_once('/') {
            if cfg.provider != provider {
                cfg.base_url = None;
                cfg.context_window = None;
            }
            cfg.provider = provider.to_owned();
            cfg.model = id.to_owned();
        } else {
            cfg.model = model_str.clone();
        }
    }
    let provider = if args.model.is_some() {
        cfg.provider.clone()
    } else {
        resumed.map_or_else(|| cfg.provider.clone(), |model| model.provider.clone())
    };
    let named = !provider.is_empty();
    if let Some(address) = args.base_url.as_ref().filter(|_| named) {
        cfg.providers.entry(provider.clone()).or_default().base_url = Some(address.clone());
    }
    if let Some(name) = args.key_env.as_ref().filter(|_| named) {
        cfg.providers.entry(provider).or_default().key_env = Some(name.clone());
    }
    if let Some(mode) = args.mode {
        cfg.permissions.mode = mode;
    }
    if let Some(effort) = args.effort {
        cfg.effort = effort;
    }
    if let Some(look) = args.look {
        cfg.look = look;
    }
    if let Some(motion) = args.motion {
        cfg.motion = motion;
    }
    if args.no_mouse {
        cfg.mouse = false;
    }
}

#[cfg(test)]
mod tests;
