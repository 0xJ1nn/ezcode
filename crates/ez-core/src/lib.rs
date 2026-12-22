//! Sessions, the turn loop, permissions, config loading, checkpoints and the event bus.

pub mod agents_md;
pub mod bus;
pub mod checkpoint;
pub mod clock;
mod command_parts;
pub mod compact;
pub mod config;
pub mod controls;
pub mod gate;
pub mod history;
pub mod permissions;
pub mod question;
mod reply;
pub mod secrets;
pub mod session;
pub mod session_log;
pub mod styles;
pub mod turn;

pub use bus::EventBus;
pub use checkpoint::{Checkpoint, CheckpointStore, RewindOutcome, RewindPreview};
pub use config::{Config, ConfigError, LayoutMode, Look, Motion, PermissionMode, PermissionRules};
pub use controls::Controls;
pub use gate::{AllowTrustedGate, ApprovalGate, ApprovalReply, DenyAllGate};
pub use permissions::{CallCheck, Decision, check_permission};
pub use question::Question;
pub use secrets::{KeychainStore, MemoryStore, SecretError, SecretStore};
pub use session::{Session, SessionSetup};
pub use session_log::{LogError, SessionStore, SessionSummary};
pub use styles::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};
pub use turn::{ToolExecutor, TurnEnd};
