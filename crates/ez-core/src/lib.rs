//! Sessions, the turn loop, permissions, config loading, checkpoints and the event bus.

pub mod agents_md;
pub mod bus;
mod changed_files;
mod check;
pub mod checkpoint;
mod checkpoint_key;
mod checkpoint_put_back;
pub mod clock;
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
pub mod config;
mod context;
pub mod controls;
mod env_key;
pub mod gate;
pub mod history;
pub mod images;
pub mod jsonc;
mod jsonc_edit;
mod keychain_answers;
mod neighbours;
mod own_command;
pub mod permissions;
mod project_config;
mod provider_config;
pub mod question;
mod reply;
pub mod secrets;
pub mod session;
pub mod session_log;
pub mod settings;
mod shadow;
mod site_desk;
mod snapshots;
pub mod styles;
mod tool_call;
pub mod turn;
pub mod usage_log;
mod visible_text;

pub use bus::EventBus;
pub use changed_files::summary;
pub use checkpoint::{CheckpointStore, FileChange, RewindOutcome, TurnMark};
pub use compact::CompactEnd;
pub use config::{Config, ConfigError, Loaded, Look, Motion, PermissionMode, PermissionRules, WhileWorking};
pub use controls::Controls;
pub use env_key::valid_variable;
pub use gate::{AllowTrustedGate, ApprovalGate, ApprovalReply, DenyAllGate};
pub use permissions::{
    CallCheck, ClosedPatterns, Decision, check_permission, closed_patterns, holds_secrets, is_closed,
};
pub use provider_config::{ProviderConfig, ProviderModelConfig};
pub use question::Question;
pub use secrets::{KeychainStore, MemoryStore, SecretError, SecretStore};
pub use session::{Session, SessionSetup};
pub use session_log::{LogError, SessionLog, SessionStore, SessionSummary};
pub use settings::Setting;
pub use site_desk::SiteDesk;
pub use styles::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};
pub use turn::{CallPlace, ToolExecutor, TurnEnd};
pub use visible_text::{is_hidden, visible_text};
