//! What going back to each turn would do, in the words the screen shows.

use ez_core::{FileChange, Session};
use ez_tools::diff::line_changes;
use ez_tui::store::{FileEffect, RewindPoint};

/// Every turn the session can go back to, oldest first, starting with 0 for its start.
pub(crate) fn rewind_points(session: &Session) -> Vec<RewindPoint> {
    let point = |turn: u64, label: &str| RewindPoint {
        turn,
        label: label.to_owned(),
        files: session
            .checkpoints
            .changes_since(turn)
            .iter()
            .map(|change| (name(session, change), effect(change)))
            .collect(),
    };
    let turns = session.checkpoints.turns();
    if turns.is_empty() {
        return Vec::new();
    }
    std::iter::once(point(0, ""))
        .chain(turns.iter().map(|checkpoint| point(checkpoint.turn, &checkpoint.label)))
        .collect()
}

fn name(session: &Session, change: &FileChange) -> String {
    let path = change.path.strip_prefix(&session.cwd).unwrap_or(&change.path);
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
