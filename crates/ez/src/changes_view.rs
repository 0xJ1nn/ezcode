//! The files a session changed, each with its difference, for the diff viewer.

use std::path::Path;

use ez_core::{CheckpointStore, FileChange, summary};
use ez_tools::diff::unified_diff;
use ez_tui::store::FileDiff;

/// Every file that differs from how the session found it.
pub(crate) fn file_diffs(checkpoints: &CheckpointStore, cwd: &Path) -> Vec<FileDiff> {
    let changes = checkpoints.changes_since(0);
    let changed = changes.iter().filter(|change| change.before != change.after);
    changed
        .map(|change| FileDiff {
            file: summary(change, cwd),
            diff: diff(change),
            changed_outside: change.changed_outside,
        })
        .collect()
}

fn diff(change: &FileChange) -> String {
    let before = change.before.as_deref().unwrap_or_default();
    let after = change.after.as_deref().unwrap_or_default();
    if before.contains(&0) || after.contains(&0) {
        return "a binary file".to_owned();
    }
    unified_diff(&String::from_utf8_lossy(before), &String::from_utf8_lossy(after))
}
