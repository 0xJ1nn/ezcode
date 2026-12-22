//! Sessions, the turn loop, permissions, config loading, checkpoints and the event bus.

pub mod agents_md;
pub mod bus;
pub mod checkpoint;
pub mod compact;
pub mod config;
pub mod permissions;
pub mod secrets;
pub mod session_log;
pub mod styles;
pub mod turn;

pub use bus::EventBus;
pub use checkpoint::{Checkpoint, CheckpointStore, RewindOutcome, RewindPreview};
pub use config::{Config, ConfigError, LayoutMode, Look, Motion, PermissionMode, PermissionRules};
pub use permissions::{CallCheck, Decision, check_permission};
pub use secrets::{KeychainStore, MemoryStore, SecretError, SecretStore};
pub use session_log::{LogError, SessionStore, SessionSummary};
pub use styles::{BarStyle, StyleChoices, TabsStyle, ThinkingStyle, TokensStyle, ToolsStyle};
pub use turn::{AllowTrustedGate, ApprovalGate, ApprovalReply, DenyAllGate, Session, ToolExecutor};
