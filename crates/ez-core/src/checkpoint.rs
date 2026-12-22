//! A checkpoint per turn: which files it changed, and what they held before and after.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ez_protocol::Event;

use crate::snapshots::Snapshots;

/// One file as a turn found it and as the turn left it. `None` means there was no file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSnapshot {
    /// Content before the turn.
    pub before: Option<Vec<u8>>,
    /// Content after the turn's last change to it.
    pub after: Option<Vec<u8>>,
}

/// One turn and the files it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    /// Turn number, counting from 1.
    pub turn: u64,
    /// The message that started the turn.
    pub message_id: String,
    /// The start of that message, for a list.
    pub label: String,
    /// The files it changed, by absolute path.
    pub files: BTreeMap<PathBuf, FileSnapshot>,
}

/// A file a session changed, across a range of turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Absolute path.
    pub path: PathBuf,
    /// Content before the first of those turns.
    pub before: Option<Vec<u8>>,
    /// Content after the last of them.
    pub after: Option<Vec<u8>>,
    /// True when something other than the session changed it since.
    pub changed_outside: bool,
}

/// What a rewind did to the files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewindOutcome {
    /// Files put back as they were.
    pub restored: Vec<PathBuf>,
    /// Files left alone because they changed outside the session, or could not be written.
    pub kept: Vec<PathBuf>,
}

/// The checkpoints of one session, oldest first.
#[derive(Debug, Default, Clone)]
pub struct CheckpointStore {
    points: Vec<Checkpoint>,
    disk: Option<Snapshots>,
}

impl CheckpointStore {
    /// Opens the checkpoints kept in `dir`, and keeps new ones there.
    pub fn open(dir: PathBuf) -> Self {
        let disk = Snapshots::new(dir);
        Self {
            points: disk.load(),
            disk: Some(disk),
        }
    }

    /// Starts the next turn and returns its number.
    pub fn begin_turn(&mut self, message_id: impl Into<String>, label: impl Into<String>) -> u64 {
        let turn = self.points.last().map_or(1, |point| point.turn + 1);
        self.points.push(Checkpoint {
            turn,
            message_id: message_id.into(),
            label: label.into(),
            files: BTreeMap::new(),
        });
        self.save();
        turn
    }

    /// Makes a checkpoint without files for each message of a session that has none on disk.
    pub(crate) fn adopt(&mut self, events: &[Event]) {
        for event in events {
            match event {
                Event::MessageUser { message_id, text, .. } => {
                    self.begin_turn(message_id.clone(), label(text));
                }
                Event::SessionRewound { turn, .. } => {
                    self.rewind(*turn);
                }
                _ => {}
            }
        }
    }

    /// Notes what a file holds just before the current turn changes it.
    pub fn record_before(&mut self, path: &Path) {
        let Some(point) = self.points.last_mut() else {
            return;
        };
        point.files.entry(path.to_path_buf()).or_insert_with(|| {
            let content = std::fs::read(path).ok();
            FileSnapshot {
                before: content.clone(),
                after: content,
            }
        });
        // On disk before the change is made, so a crash in between can still be undone.
        self.save();
    }

    /// Notes what the file holds now that the turn changed it.
    pub fn record_after(&mut self, path: &Path) {
        if let Some(file) = self.points.last_mut().and_then(|point| point.files.get_mut(path)) {
            file.after = std::fs::read(path).ok();
            self.save();
        }
    }

    /// Every checkpoint, oldest first.
    pub fn list(&self) -> &[Checkpoint] {
        &self.points
    }

    /// The files that differ because of the turns after `turn`, compared with what is on disk now.
    pub fn changes_since(&self, turn: u64) -> Vec<FileChange> {
        let mut found: BTreeMap<&PathBuf, FileChange> = BTreeMap::new();
        for point in self.points.iter().filter(|point| point.turn > turn) {
            for (path, file) in &point.files {
                let change = found.entry(path).or_insert_with(|| FileChange {
                    path: path.clone(),
                    before: file.before.clone(),
                    after: file.before.clone(),
                    changed_outside: false,
                });
                change.changed_outside |= change.after != file.before;
                change.after.clone_from(&file.after);
            }
        }
        found
            .into_values()
            .map(|change| FileChange {
                changed_outside: change.changed_outside || std::fs::read(&change.path).ok() != change.after,
                ..change
            })
            .filter(|change| change.before != change.after || change.changed_outside)
            .collect()
    }

    /// Puts files back as they were at the end of `turn` and forgets the turns after it.
    pub fn rewind(&mut self, turn: u64) -> RewindOutcome {
        let mut outcome = RewindOutcome::default();
        for change in self.changes_since(turn) {
            if !change.changed_outside && put_back(&change).is_ok() {
                outcome.restored.push(change.path);
            } else {
                outcome.kept.push(change.path);
            }
        }
        if let Some(disk) = &self.disk {
            for point in self.points.iter().filter(|point| point.turn > turn) {
                disk.forget(point.turn);
            }
        }
        self.points.retain(|point| point.turn <= turn);
        outcome
    }

    fn save(&self) {
        if let (Some(disk), Some(point)) = (&self.disk, self.points.last()) {
            let _ = disk.save(point);
        }
    }
}

/// The start of a message, short enough for a list.
pub(crate) fn label(text: &str) -> String {
    text.trim()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(60)
        .collect()
}

fn put_back(change: &FileChange) -> std::io::Result<()> {
    match &change.before {
        Some(content) => {
            if let Some(parent) = change.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&change.path, content)
        }
        None => std::fs::remove_file(&change.path),
    }
}
