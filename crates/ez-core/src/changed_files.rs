//! What a session changed so far, as the files panel lists it.

use ez_protocol::{ChangedFile, FileKind};
use similar::{ChangeTag, TextDiff};
use std::path::Path;

use crate::checkpoint::{CheckpointStore, FileChange};

/// Every file the session changed and that still differs from how the session found it.
pub(crate) async fn changed_files(checkpoints: &CheckpointStore, cwd: &Path) -> Vec<ChangedFile> {
    let changes = checkpoints.changes_since_async(0).await;
    changes
        .iter()
        .filter(|change| change.before != change.after)
        .map(|change| summary(change, cwd))
        .collect()
}

/// One change as a path, a kind and two counts.
pub fn summary(change: &FileChange, cwd: &Path) -> ChangedFile {
    let text = |content: &Option<Vec<u8>>| String::from_utf8_lossy(content.as_deref().unwrap_or_default()).into_owned();
    let (before, after) = (text(&change.before), text(&change.after));
    let diff = TextDiff::from_lines(&before, &after);
    let count = |tag| diff.iter_all_changes().filter(|line| line.tag() == tag).count() as u64;
    ChangedFile {
        path: change
            .path
            .strip_prefix(cwd)
            .unwrap_or(&change.path)
            .display()
            .to_string(),
        kind: match (&change.before, &change.after) {
            (None, _) => FileKind::Added,
            (Some(_), None) => FileKind::Deleted,
            (Some(_), Some(_)) => FileKind::Modified,
        },
        added: count(ChangeTag::Insert),
        removed: count(ChangeTag::Delete),
    }
}
