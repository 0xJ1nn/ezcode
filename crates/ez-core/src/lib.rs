//! Sessions, the turn loop, permissions, config loading, checkpoints and the event bus.

pub mod agents_md;
pub mod bus;
mod changed_files;
mod check;
pub mod checkpoint;
mod checkpoint_key;
mod checkpoint_put_back;
pub mod clock;
mod code_checks;
mod command_expansions;
mod command_here;
#[cfg(windows)]
mod command_heredocs;
mod command_parts;
#[cfg(windows)]
mod command_powershell;
mod command_spellings;
mod command_words;
pub mod compact;
mod config;
mod context;
pub mod controls;
mod env_key;
pub mod gate;
mod guest;
pub mod history;
mod hooks;
pub mod images;
pub mod jsonc;
mod jsonc_edit;
mod keychain_answers;
mod meant_call;
mod neighbours;
pub mod oauth_tokens;
mod own_command;
pub mod permissions;
mod plan_mode;
mod project_config;
mod provider_config;
mod question;
mod reply;
mod routes;
pub mod secrets;
pub mod session;
pub mod session_log;
mod shadow;
mod site_desk;
mod snapshots;
mod tool_call;
pub mod turn;
mod turn_end;
pub mod usage_log;
mod visible_text;

pub use bus::EventBus;
pub use changed_files::summary;
pub use checkpoint::{CheckpointStore, FileChange, RewindOutcome, TurnMark};
pub use code_checks::{Checking, CodeChecks};
pub use compact::CompactEnd;
pub use config::{ConfigError, Loaded, ProjectHooks, load_config, load_project_hooks, save_config, user_config_path};
pub use controls::Controls;
pub use env_key::valid_variable;
pub use gate::{AllowTrustedGate, ApprovalGate, DenyAllGate};
pub use guest::{Answer, Errand, Outcome, run_guest};
pub use hooks::{HeardCall, Hearing, HookRunner, Moment, Scene, Word};
pub use oauth_tokens::OAuthTokens;
pub use permissions::{
    CallCheck, ClosedPatterns, Decision, check_permission, closed_patterns, holds_secrets, is_built_in, is_closed,
};
pub use question::question;
pub use routes::{Connecting, ModelSource};
pub use secrets::{KeychainStore, MemoryStore, SecretError, SecretStore};
pub use session::{Session, SessionSetup};
pub use session_log::{LogError, SessionLog, SessionStore, SessionSummary};
pub use site_desk::SiteDesk;
pub use turn::{CallPlace, ToolExecutor, TurnEnd};
pub use visible_text::{is_hidden, visible_text};
