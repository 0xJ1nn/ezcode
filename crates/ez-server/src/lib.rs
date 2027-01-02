//! The background server: one process that holds the running sessions of a user, and the windows onto it.
//!
//! It listens where only the user can reach it; `listen` says how on each system. The operating system
//! frees its lock when it ends, however it ends, so there is never more than one and never a stale one.

#![forbid(unsafe_code)]

mod branch;
mod changes_view;
mod code_checks;
mod error;
pub mod hooks;
mod host;
#[cfg_attr(unix, path = "listen_unix.rs")]
#[cfg_attr(windows, path = "listen_windows.rs")]
mod listen;
mod lock;
mod mcp;
mod model_routes;
mod model_servers;
mod new_key;
mod own_host;
mod prompt;
mod provider_key;
mod providers;
pub mod remote_pair;
pub mod remote_serve;
mod remote_ws;
mod rewind_view;
mod saved_keys;
mod saved_sessions;
mod serve;
mod tools_adapter;
mod tui_session;

pub use branch::branch;
pub use code_checks::language_servers;
pub use error::{ConnectError, ServeError};
pub use ez_ext::{ConnectError as McpError, Ended, PROJECT_MCP_FILE};
pub use hooks::SessionHooks;
pub use mcp::{McpServers, OneServer, in_words as mcp_in_words};
pub use model_routes::AnyModel;
pub use model_servers::models_here;
pub use new_key::{save_key, try_key};
pub use own_host::host_here;
pub use prompt::run_prompt;
pub use provider_key::{find_key_with, key_allowed, key_variable_with};
pub use providers::{Configured, Connected, connect, target};
pub use remote_pair::{PairRegistry, send_envelope};
pub use remote_serve::{RemoteServer, host_display_name};
pub use saved_keys::{forget_key, remember_key, saved_keys};
pub use serve::run;
pub use tools_adapter::BuiltinTools;
pub use tui_session::{Instructions, record_turn_usage, session_setup, session_setup_with, skills_for};
