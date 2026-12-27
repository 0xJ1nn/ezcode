//! Finds the most recent session for a folder to continue.

use std::path::{Path, PathBuf};

use ez_core::SessionStore;
use ez_protocol::{Event, ModelId};

use crate::headless::Resume;

/// The most recent saved session started in `cwd`, when one can be opened.
pub(crate) fn latest_session(cwd: &Path) -> Option<String> {
    let dir = ez_core::session_log::default_sessions_dir()?;
    let store = SessionStore::open(dir).ok()?;
    let wanted = canonical(cwd);
    for summary in store.list() {
        if canonical(Path::new(&summary.cwd)) == wanted && store.load(&summary.id).is_ok() {
            return Some(summary.id);
        }
    }
    None
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The model a resumed session last used.
pub(crate) fn resumed_model(resume: &Resume) -> Option<ModelId> {
    resume.events.iter().rev().find_map(|event| {
        if let Event::SessionStarted { model, .. } | Event::ModelSwitched { model, .. } = event {
            Some(model.clone())
        } else {
            None
        }
    })
}
