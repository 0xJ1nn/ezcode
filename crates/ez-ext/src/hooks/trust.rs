//! Which hooks of which projects the user has agreed to.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ez_protocol::Hooks;

use super::HookSet;
use crate::marks::TrustStatus;
use crate::trust::{TrustError, write_private};

/// The file that keeps the user's answers. It is read each time, since another session or `ez hooks` may write it.
#[derive(Debug, Clone)]
pub struct HookTrust {
    path: PathBuf,
}

type Agreed = BTreeMap<String, Hooks>;

impl HookTrust {
    /// The answers kept at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Whether the user has agreed to these hooks as they are.
    pub fn check(&self, set: &HookSet) -> Result<TrustStatus, TrustError> {
        Ok(match self.read()?.get(&key(&set.folder)) {
            None => TrustStatus::New,
            Some(agreed) if *agreed == set.hooks => TrustStatus::Agreed,
            Some(_) => TrustStatus::Changed { what: Vec::new() },
        })
    }

    /// Keeps the user's yes to these hooks.
    pub fn agree(&self, set: &HookSet) -> Result<(), TrustError> {
        let mut all = self.read()?;
        all.insert(key(&set.folder), set.hooks.clone());
        self.write(&all)
    }

    /// Takes the user's yes to the hooks of `folder` back. False when there was none.
    pub fn forget(&self, folder: &Path) -> Result<bool, TrustError> {
        let mut all = self.read()?;
        if all.remove(&key(folder)).is_none() {
            return Ok(false);
        }
        self.write(&all)?;
        Ok(true)
    }

    fn read(&self) -> Result<Agreed, TrustError> {
        let path = || self.path.display().to_string();
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).map_err(|source| TrustError::Json { path: path(), source }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Agreed::default()),
            Err(source) => Err(TrustError::Io { path: path(), source }),
        }
    }

    fn write(&self, all: &Agreed) -> Result<(), TrustError> {
        let path = || self.path.display().to_string();
        let text = serde_json::to_string_pretty(all).map_err(|source| TrustError::Json { path: path(), source })?;
        write_private(&self.path, &text).map_err(|source| TrustError::Io { path: path(), source })
    }
}

fn key(folder: &Path) -> String {
    let real = fs::canonicalize(folder);
    real.as_deref().unwrap_or(folder).display().to_string()
}
