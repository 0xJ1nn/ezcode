//! Asks language servers what is wrong with the code after a change.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use ez_protocol::{Environment, Guests, Lsp};

mod checks;
mod dispatch;
mod findings;
mod known;
mod last_words;
mod message;
mod process;
mod requests;
mod server;
mod sync;
mod uri;

pub use checks::LanguageServers;

/// A program with everything it is started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// The executable to run.
    pub program: String,
    /// Arguments passed to the executable.
    pub args: Vec<String>,
    /// Extra environment variables added by the wrapper.
    pub env: Vec<(String, String)>,
}

/// Puts the program into the sandbox, or leaves it as it is.
pub type Wrap = Box<dyn Fn(Launch) -> Launch + Send + Sync>;

/// Everything needed to start and talk to the language servers of a session.
pub struct Setup {
    /// Which servers to use and how to override them.
    pub lsp: Lsp,
    /// Limits applied to guest server processes.
    pub guests: Guests,
    /// The project's root folder.
    pub folder: PathBuf,
    /// The terminal's environment variables.
    pub env: Environment,
    /// Wraps each launch before starting it.
    pub wrap: Wrap,
    /// Reports one-line notices to the user.
    pub tell: Box<dyn Fn(String) + Send + Sync>,
}
