//! What a window looks up about a project and the work in it.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use ez_core::clock::{unix_secs, utc_offset};
use ez_core::spend::spend;
use ez_core::{CheckpointStore, usage_log};
use ez_protocol::UiUpdate;
use ez_tools::commits::commits;
use ez_tools::project_files::project_files;

use crate::changes_view::file_diffs;
use crate::host::catalog::{SharedCatalog, lock};
use crate::host::live::Live;

/// Tells the screen about the project's files, also while a turn holds the session.
pub(super) struct Files {
    pub(super) id: String,
    pub(super) cwd: PathBuf,
    pub(super) checkpoints: CheckpointStore,
    pub(super) catalog: SharedCatalog,
    pub(super) live: Arc<Live>,
}

impl Files {
    /// Lists the project's files, which can take a moment in a large one.
    pub(super) fn send_files(&self) {
        let (id, cwd, live) = (self.id.clone(), self.cwd.clone(), Arc::clone(&self.live));
        tokio::task::spawn_blocking(move || {
            live.send(&UiUpdate::ProjectFiles(id, project_files(&cwd)));
        });
    }

    pub(super) fn send_commits(&self) {
        let (id, cwd, live) = (self.id.clone(), self.cwd.clone(), Arc::clone(&self.live));
        tokio::task::spawn_blocking(move || live.send(&UiUpdate::Commits(id, commits(&cwd))));
    }

    /// Works out what the session cost from the log of all turns.
    pub(super) fn send_spend(&self) {
        let (id, catalog, live) = (self.id.clone(), Arc::clone(&self.catalog), Arc::clone(&self.live));
        tokio::task::spawn_blocking(move || {
            let log = usage_log::default_path().map(|path| usage_log::read(&path));
            let prices = lock(&catalog).list.clone();
            let all = spend(&log.unwrap_or_default(), &prices, &id, unix_secs(), utc_offset());
            live.send(&UiUpdate::Spend(id, all));
        });
    }

    pub(super) fn send_changes(&self) {
        let (id, cwd, checkpoints, live) = (
            self.id.clone(),
            self.cwd.clone(),
            self.checkpoints.clone(),
            Arc::clone(&self.live),
        );
        tokio::task::spawn_blocking(move || {
            // Read and sent in one go, so an older look at the files never replaces a newer one.
            let _sending = live.sending_changes.lock().unwrap_or_else(PoisonError::into_inner);
            let files = file_diffs(&checkpoints, &cwd);
            live.send(&UiUpdate::Changes(id, files));
        });
    }
}
