//! What others bring to ezCODE: the tools of MCP servers, offered as `ez_tools::OutsideTool`, and hooks.

#![forbid(unsafe_code)]

mod call_result;
mod connection;
mod expand;
mod ground;
mod handler;
mod hooks;
mod launch;
mod marks;
mod project_file;
mod servers;
mod sign_in;
mod tool;
mod trust;

pub use ez_protocol::{ServerStatus, Source};
pub use ground::{Found, Ground, ServerEntry};
pub use hooks::{HookCommands, HookSet, HookTrust};
pub use launch::ConnectError;
pub use marks::{ToolMark, TrustStatus};
pub use project_file::{PROJECT_MCP_FILE, ProjectFile, ProjectFileError, SkippedServer, read_project_file};
pub use servers::{ConnectionLimits, ServerState, Servers};
pub use sign_in::kept::SignIns;
pub use sign_in::{Ended, SignIn, SignInError};
pub use trust::{Trust, TrustError};
