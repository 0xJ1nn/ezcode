//! What going back to each turn would do, in the words the screen shows.

use std::path::Path;

use ez_core::{CheckpointStore, FileChange};
use ez_tools::diff::line_changes;
use ez_tui::store::{FileEffect, RewindPoint};

/// Every turn the session can go back to, oldest first, starting with 0 for its start.
pub(crate) fn rewind_points(checkpoints: &CheckpointStore, cwd: &Path) -> Vec<RewindPoint> {
    let point = |turn: u64, label: &str| RewindPoint {
        turn,
        label: label.to_owned(),
        files: checkpoints
            .changes_since(turn)
            .iter()
            .map(|change| (name(cwd, change), effect(change)))
            .collect(),
    };
    let turns = checkpoints.turns();
    if turns.is_empty() {
        return Vec::new();
    }
    std::iter::once(point(0, ""))
        .chain(turns.iter().map(|checkpoint| point(checkpoint.turn, &checkpoint.label)))
        .collect()
}

fn name(cwd: &Path, change: &FileChange) -> String {
    let path = change.path.strip_prefix(cwd).unwrap_or(&change.path);
    path.display().to_string()
}

fn effect(change: &FileChange) -> FileEffect {
    if change.changed_outside {
        return FileEffect::Kept;
    }
    let Some(before) = &change.before else {
        return FileEffect::Removed;
    };
    let after = change.after.as_deref().unwrap_or_default();
    let (added, removed) = line_changes(&String::from_utf8_lossy(before), &String::from_utf8_lossy(after));
    FileEffect::Undone { added, removed }
}
