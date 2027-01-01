//! Where the server of a user is, and which ez runs.

use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::connect::private_folder;

/// Where the server keeps its lock, its log and the way to reach it.
#[derive(Debug, Clone)]
pub struct Place(PathBuf);

impl Place {
    /// Opens the folder, closed to everybody else.
    pub fn open(dir: &Path) -> io::Result<Self> {
        private_folder(dir)?;
        Ok(Self(dir.to_path_buf()))
    }

    /// The folder of the server, beside the sessions. `None` without a home folder.
    pub fn folder() -> Option<PathBuf> {
        Some(ez_protocol::home::state_dir()?.join("ezcode").join("server"))
    }

    /// The file whoever serves holds the lock of.
    pub fn lock(&self) -> PathBuf {
        self.0.join("lock")
    }

    /// What the server has to say about itself.
    pub fn log(&self) -> PathBuf {
        self.0.join("log")
    }

    /// The socket windows connect to.
    #[cfg(unix)]
    pub fn socket(&self) -> PathBuf {
        self.0.join("socket")
    }

    /// What a caller has to show.
    #[cfg(windows)]
    pub fn token(&self) -> PathBuf {
        self.0.join("token")
    }

    /// The port windows connect to.
    #[cfg(windows)]
    pub fn address(&self) -> PathBuf {
        self.0.join("address")
    }
}

/// An ez on disk. The one written last is the newest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Where it is.
    pub path: PathBuf,
    /// When it was written, in milliseconds since 1970.
    pub stamp: u64,
}

impl Program {
    /// The program of this process. Asked at its start: an update may replace the file later.
    pub fn this() -> io::Result<Self> {
        Self::at(std::env::current_exe()?)
    }

    /// The program in this file, for a window that is not ez itself.
    pub fn at(path: PathBuf) -> io::Result<Self> {
        let written = path.metadata()?.modified()?;
        let stamp = written
            .duration_since(UNIX_EPOCH)
            .map_or(0, |age| age.as_millis() as u64);
        Ok(Self { path, stamp })
    }
}
