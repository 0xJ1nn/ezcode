//! The background server: one process that holds the running sessions of a user, and the windows onto it.
//!
//! It listens on a socket in a folder only the user can open. The operating system frees its lock when it
//! ends, however it ends, so there is never more than one and never a stale one.

#[cfg_attr(windows, path = "call_windows.rs")]
mod call;
mod command;
#[cfg_attr(windows, path = "serve_windows.rs")]
mod serve;
mod wire;

use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub(crate) use crate::server::call::call;
pub(crate) use crate::server::command::{status, stop};
pub(crate) use crate::server::serve::run;
pub(crate) use crate::server::wire::{Hello, News, WIRE, Wants, line};

/// Where the server keeps its socket, its lock and its log.
#[derive(Debug, Clone)]
pub(crate) struct Place(PathBuf);

impl Place {
    /// Opens the folder, closed to everybody else.
    pub(crate) fn open(dir: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::fs::{DirBuilder, Permissions};
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
            std::fs::set_permissions(dir, Permissions::from_mode(0o700))?;
        }
        #[cfg(windows)]
        {
            std::fs::create_dir_all(dir)?;
            if !ez_sandbox::win_acl::restrict_to_current_user(dir) {
                return Err(io::Error::other("cannot restrict the server folder"));
            }
        }
        #[cfg(not(any(unix, windows)))]
        std::fs::create_dir_all(dir)?;
        Ok(Self(dir.to_path_buf()))
    }

    #[cfg(unix)]
    fn socket(&self) -> PathBuf {
        self.0.join("socket")
    }

    #[cfg(windows)]
    fn token_file(&self) -> PathBuf {
        self.0.join("token")
    }

    #[cfg(windows)]
    fn address_file(&self) -> PathBuf {
        self.0.join("address")
    }

    fn lock(&self) -> PathBuf {
        self.0.join("lock")
    }

    fn log(&self) -> PathBuf {
        self.0.join("log")
    }
}

/// The connection to a local server.
#[cfg(unix)]
pub(crate) type Stream = std::os::unix::net::UnixStream;

/// The connection to a local server.
#[cfg(windows)]
pub(crate) type Stream = std::net::TcpStream;

/// An ez on disk. The one written last is the newest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Program {
    pub(crate) path: PathBuf,
    pub(crate) stamp: u64,
}

impl Program {
    /// The program of this process. Asked at its start: an update may replace the file later.
    pub(crate) fn this() -> io::Result<Self> {
        let path = std::env::current_exe()?;
        let written = path.metadata()?.modified()?;
        let stamp = written
            .duration_since(UNIX_EPOCH)
            .map_or(0, |age| age.as_millis() as u64);
        Ok(Self { path, stamp })
    }
}
