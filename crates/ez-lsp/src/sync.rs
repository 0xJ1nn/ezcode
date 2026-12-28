//! Synchronizing open documents, watched files, saves, and diagnostic pulls for a change.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::findings::WaitTarget;
use crate::known::ServerSpec;
use crate::server::Server;
use crate::uri;

/// Syncs open documents against disk, sends watched-file and save events, and returns wait targets.
pub(crate) async fn sync_files(
    server: &Server,
    spec: &ServerSpec,
    folder: &Path,
    changed: &[PathBuf],
) -> Vec<WaitTarget> {
    let was_open: HashSet<PathBuf> = server.open_paths().into_iter().collect();
    sync_open_docs(server, &was_open).await;
    let watch_events = open_new_and_collect_events(server, spec, changed, &was_open).await;
    server.did_change_watched_files(&watch_events);
    save_and_build_targets(server, folder, changed)
}

async fn sync_open_docs(server: &Server, was_open: &HashSet<PathBuf>) {
    for path in was_open {
        match tokio::fs::read(path).await {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => server.sync_change(path, text),
                Err(_) => server.did_close(path),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => server.did_close(path),
            Err(_) => {}
        }
    }
}

async fn open_new_and_collect_events(
    server: &Server,
    spec: &ServerSpec,
    changed: &[PathBuf],
    was_open: &HashSet<PathBuf>,
) -> Vec<(PathBuf, u8)> {
    let mut watch_events = Vec::with_capacity(changed.len());
    for path in changed {
        if was_open.contains(path) {
            let exists = tokio::fs::try_exists(path).await.unwrap_or(false);
            let kind = if exists { 2 } else { 3 };
            watch_events.push((path.clone(), kind));
            continue;
        }
        match tokio::fs::read(path).await {
            Ok(bytes) => {
                watch_events.push((path.clone(), 1));
                if !server.is_open(path)
                    && let Ok(text) = String::from_utf8(bytes)
                    && let Some(lang) = spec.language_for(path)
                {
                    server.did_open(path, lang, text);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                watch_events.push((path.clone(), 3));
            }
            Err(_) => {}
        }
    }
    watch_events
}

fn save_and_build_targets(server: &Server, folder: &Path, changed: &[PathBuf]) -> Vec<WaitTarget> {
    let mut seen = HashSet::new();
    let mut targets = Vec::new();
    for path in changed {
        if !seen.insert(path) {
            continue;
        }
        let Some(version) = server.open_version(path) else {
            continue;
        };
        let Some(rel_path) = uri::relative_path(folder, path) else {
            continue;
        };
        let pull_done = server.save_and_pull(path);
        targets.push(WaitTarget {
            path: path.clone(),
            rel_path,
            sent_version: version,
            pull_done,
        });
    }
    targets
}
