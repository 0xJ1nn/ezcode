//! Per-turn file checkpoints supporting safe rewind with external-edit conflict detection.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Snapshot of a single file immediately before the turn modified it.
#[derive(Debug, Clone)]
pub struct FileSnapshot {
    /// Original content before the turn (`None` when the file did not exist yet).
    pub before: Option<Vec<u8>>,
    /// Content written by the turn (`None` until recorded after the write).
    pub after: Option<Vec<u8>>,
}

/// One rewindable turn checkpoint recording every file touched during that turn.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    /// Monotonic 1-based turn number.
    pub turn: u64,
    /// Short summary label shown in the Rewind screen.
    pub label: String,
    /// Map of absolute file paths to their pre/post snapshots.
    pub files: BTreeMap<PathBuf, FileSnapshot>,
}

/// Preview of what rewinding to a turn would restore or conflict with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindPreview {
    /// Target turn number to restore back to (turns strictly after this are undone).
    pub target_turn: u64,
    /// Files that would be restored or removed cleanly.
    pub clean_files: Vec<PathBuf>,
    /// Files modified outside ezCODE after the checkpointed turn.
    pub conflicted_files: Vec<PathBuf>,
    /// Number of later turns rolled back.
    pub undone_turns: usize,
}

/// Result of executing a rewind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindOutcome {
    /// Files successfully restored to their pre-change bytes or removed.
    pub restored: Vec<PathBuf>,
    /// Files skipped because they changed externally and `force` was false.
    pub skipped_conflicts: Vec<PathBuf>,
}

/// In-memory checkpoint history for one session.
#[derive(Debug, Default, Clone)]
pub struct CheckpointStore {
    checkpoints: Vec<Checkpoint>,
}

impl CheckpointStore {
    /// Starts a new checkpoint entry for `turn`.
    pub fn begin_turn(&mut self, turn: u64, label: impl Into<String>) {
        self.checkpoints.push(Checkpoint {
            turn,
            label: label.into(),
            files: BTreeMap::new(),
        });
    }

    /// Records a file's original bytes before the current turn edits or creates it.
    pub fn record_before(&mut self, path: &Path) {
        let Some(current) = self.checkpoints.last_mut() else {
            return;
        };
        current.files.entry(path.to_path_buf()).or_insert_with(|| FileSnapshot {
            before: std::fs::read(path).ok(),
            after: None,
        });
    }

    /// Records a file's resulting bytes after the current turn modifies it.
    pub fn record_after(&mut self, path: &Path) {
        let Some(current) = self.checkpoints.last_mut() else {
            return;
        };
        if let Some(entry) = current.files.get_mut(path) {
            entry.after = std::fs::read(path).ok();
        }
    }

    /// Returns all recorded checkpoints, oldest first.
    pub fn list(&self) -> &[Checkpoint] {
        &self.checkpoints
    }

    /// Builds a dry-run preview of rewinding to `target_turn` (undoing turns `> target_turn`).
    pub fn preview(&self, target_turn: u64) -> RewindPreview {
        let mut first_before: BTreeMap<PathBuf, Option<Vec<u8>>> = BTreeMap::new();
        let mut last_after: BTreeMap<PathBuf, Option<Vec<u8>>> = BTreeMap::new();
        let mut undone_turns = 0usize;
        for cp in &self.checkpoints {
            if cp.turn <= target_turn {
                continue;
            }
            undone_turns += 1;
            for (path, snap) in &cp.files {
                first_before.entry(path.clone()).or_insert_with(|| snap.before.clone());
                last_after.insert(path.clone(), snap.after.clone());
            }
        }
        let mut clean_files = Vec::new();
        let mut conflicted_files = Vec::new();
        for path in first_before.keys() {
            let current = std::fs::read(path).ok();
            let expected = last_after.get(path).cloned().flatten();
            if expected.is_some() && current != expected {
                conflicted_files.push(path.clone());
            } else {
                clean_files.push(path.clone());
            }
        }
        RewindPreview {
            target_turn,
            clean_files,
            conflicted_files,
            undone_turns,
        }
    }

    /// Restores files modified after `target_turn`, skipping conflicts unless `overwrite_conflicts` is true.
    pub fn rewind(&mut self, target_turn: u64, overwrite_conflicts: bool) -> RewindOutcome {
        let mut first_before: BTreeMap<PathBuf, Option<Vec<u8>>> = BTreeMap::new();
        let mut last_after: BTreeMap<PathBuf, Option<Vec<u8>>> = BTreeMap::new();
        for cp in &self.checkpoints {
            if cp.turn <= target_turn {
                continue;
            }
            for (path, snap) in &cp.files {
                first_before.entry(path.clone()).or_insert_with(|| snap.before.clone());
                last_after.insert(path.clone(), snap.after.clone());
            }
        }
        let mut restored = Vec::new();
        let mut skipped_conflicts = Vec::new();
        for (path, before) in first_before {
            let current = std::fs::read(&path).ok();
            let expected = last_after.get(&path).cloned().flatten();
            if expected.is_some() && current != expected && !overwrite_conflicts {
                skipped_conflicts.push(path);
                continue;
            }
            let ok = match before {
                Some(bytes) => {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::write(&path, bytes).is_ok()
                }
                None => !path.exists() || std::fs::remove_file(&path).is_ok(),
            };
            if ok {
                restored.push(path);
            }
        }
        self.checkpoints.retain(|cp| cp.turn <= target_turn);
        RewindOutcome {
            restored,
            skipped_conflicts,
        }
    }
}
