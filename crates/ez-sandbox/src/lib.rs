//! Runs a command so that it can change only the project and reach only what it was given.

use std::path::PathBuf;

#[cfg(any(target_os = "linux", all(test, unix)))]
mod bridge;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod closed;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod filter;
#[cfg(target_os = "linux")]
mod kernel;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "macos", all(test, unix)))]
mod macos;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod mounts;
#[cfg(unix)]
mod places;
mod proxy;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod stand_ins;
#[cfg(windows)]
pub mod win_acl;
#[cfg(windows)]
pub mod win_cred;
#[cfg(windows)]
pub mod win_time;

#[cfg(target_os = "linux")]
pub use linux::{run_fence, set_helper};
pub use proxy::{AskSite, Proxy, is_public_ip};

/// Files and folders of a project that another program runs or obeys later, so changing one does more than it
/// seems to. Git's are apart: it needs to write to its folder, only not to every place in it.
pub const RUNS_LATER: [&str; 19] = [
    ".agents",
    ".bash_profile",
    ".bashrc",
    ".claude",
    ".codex",
    ".config",
    ".cursor",
    ".envrc",
    ".ez",
    ".gitconfig",
    ".husky",
    ".idea",
    ".mcp.json",
    ".profile",
    ".ssh",
    ".vscode",
    ".zprofile",
    ".zshenv",
    ".zshrc",
];

/// What a command inside the sandbox may touch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    /// The project's folder. Commands may change it, except for what other programs run later.
    pub root: PathBuf,
    /// The user's home folder. The places in it that hold keys cannot be read.
    pub home: PathBuf,
    /// Folders that can be read although they lie in a place with keys, such as the user's skills.
    pub readable: Vec<PathBuf>,
    /// Folders for temporary files, which commands may change too. See [`temporary_folders`].
    pub temporary: Vec<PathBuf>,
    /// Names of secret files a command cannot read or change.
    pub secrets: Vec<String>,
    /// Names of files that stay readable although they match `secrets`, such as copies.
    pub copies: Vec<String>,
    /// Paths from the project root that an allow rule keeps readable.
    pub allowed: Vec<String>,
    /// Patterns for paths a deny rule keeps closed, from the project root.
    pub denied: Vec<String>,
    /// A port on this computer that leads to the network. Without one there is no network.
    pub proxy: Option<u16>,
}

/// A command ready to start inside the sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fenced {
    /// The program to start.
    pub program: String,
    /// Its arguments, the command among them.
    pub args: Vec<String>,
    /// Variables to set for it.
    pub env: Vec<(String, String)>,
}

/// The folders this system and its programs keep temporary files in.
pub fn temporary_folders() -> Vec<PathBuf> {
    vec![std::env::temp_dir(), PathBuf::from("/tmp")]
}

/// Whether this computer can fence a command. It is tried once, with a command that does nothing.
pub fn is_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        #[cfg(target_os = "macos")]
        return macos::works();
        #[cfg(target_os = "linux")]
        return linux::works();
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        return false;
    })
}

impl Fence {
    /// The same command, inside the sandbox. `None` where there is none, so nothing runs unfenced by mistake.
    pub fn wrap(&self, program: &str, args: &[String]) -> Option<Fenced> {
        #[cfg(target_os = "macos")]
        return Some(self.with_environment(macos::wrap(self, program, args)));
        #[cfg(target_os = "linux")]
        return Some(self.with_environment(linux::wrap(self, linux::Part::Command, program, args)?));
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (program, args);
            None
        }
    }

    /// The same for a program that runs beside the user's own work, such as a language server. On Linux it cannot
    /// add anything at the top of the project, where [`Fence::wrap`] has empty folders stand in for a while.
    pub fn wrap_server(&self, program: &str, args: &[String]) -> Option<Fenced> {
        #[cfg(target_os = "linux")]
        return Some(self.with_environment(linux::wrap(self, linux::Part::Server, program, args)?));
        #[cfg(not(target_os = "linux"))]
        self.wrap(program, args)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn with_environment(&self, mut fenced: Fenced) -> Fenced {
        fenced.env.extend(places::environment(&self.home, self.proxy));
        fenced
    }
}
