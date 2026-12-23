//! A checkpoint per turn: which files it changed, and what they held before and after.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_protocol::Event;

use crate::snapshots::Snapshots;

/// One file as a turn found it and as the turn left it. `None` means there was no file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileSnapshot {
    /// Content before the turn.
    pub before: Option<Vec<u8>>,
    /// Content after the turn's last change to it.
    pub after: Option<Vec<u8>>,
    /// True when another session may have made some of these changes, so nobody can tell whose they are.
    pub shared: bool,
}

/// One turn and the files it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    pub mark: TurnMark,
    /// The files it changed, by absolute path.
    pub files: BTreeMap<PathBuf, FileSnapshot>,
}

/// A turn the session can go back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnMark {
    /// Turn number, counting from 1.
    pub turn: u64,
    /// The message that started the turn.
    pub message_id: String,
    /// The start of that message, for a list.
    pub label: String,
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
    /// True when something other than the session changed it since, or may have changed it at the same time.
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

/// The checkpoints of one session, oldest first. A clone is the same list, so the screen can ask what
/// changed while a turn is still changing it.
#[derive(Debug, Default, Clone)]
pub struct CheckpointStore {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug, Default)]
struct Inner {
    points: Vec<Checkpoint>,
    disk: Option<Snapshots>,
}

impl CheckpointStore {
    /// Opens the checkpoints kept in `dir`, and keeps new ones there.
    pub fn open(dir: PathBuf) -> Self {
        let disk = Snapshots::new(dir);
        let inner = Inner {
            points: disk.load(),
            disk: Some(disk),
        };
        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts the next turn and returns its number.
    pub fn begin_turn(&self, message_id: impl Into<String>, label: impl Into<String>) -> u64 {
        let mut inner = self.lock();
        let turn = inner.points.last().map_or(1, |point| point.mark.turn + 1);
        let mark = TurnMark {
            turn,
            message_id: message_id.into(),
            label: label.into(),
        };
        inner.points.push(Checkpoint {
            mark,
            files: BTreeMap::new(),
        });
        inner.save();
        turn
    }

    /// Makes a checkpoint without files for each message of a session that has none on disk.
    pub(crate) fn adopt(&self, events: &[Event]) {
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
    pub fn record_before(&self, path: &Path) {
        let mut inner = self.lock();
        let Some(point) = inner.points.last_mut() else {
            return;
        };
        point.files.entry(path.to_path_buf()).or_insert_with(|| {
            let content = std::fs::read(path).ok();
            FileSnapshot {
                before: content.clone(),
                after: content,
                shared: false,
            }
        });
        // On disk before the change is made, so a crash in between can still be undone.
        inner.save();
    }

    /// Notes what the file holds now that the turn changed it.
    pub fn record_after(&self, path: &Path) {
        let mut inner = self.lock();
        let file = inner.points.last_mut().and_then(|point| point.files.get_mut(path));
        if let Some(file) = file {
            file.after = std::fs::read(path).ok();
            inner.save();
        }
    }

    /// Notes files a command changed, with what they held before and after it.
    pub(crate) fn record_changes(&self, changes: Vec<(PathBuf, FileSnapshot)>) {
        let mut inner = self.lock();
        let Some(point) = inner.points.last_mut() else {
            return;
        };
        for (path, change) in changes {
            match point.files.get_mut(&path) {
                Some(file) => {
                    file.after = change.after;
                    file.shared |= change.shared;
                }
                None => {
                    point.files.insert(path, change);
                }
            }
        }
        inner.save();
    }

    /// Every turn, oldest first.
    pub fn turns(&self) -> Vec<TurnMark> {
        self.lock().points.iter().map(|point| point.mark.clone()).collect()
    }

    /// The files that differ because of the turns after `turn`, compared with what is on disk now.
    pub fn changes_since(&self, turn: u64) -> Vec<FileChange> {
        self.lock().changes_since(turn)
    }

    /// Puts files back as they were at the end of `turn` and forgets the turns after it.
    pub fn rewind(&self, turn: u64) -> RewindOutcome {
        let mut inner = self.lock();
        let mut outcome = RewindOutcome::default();
        for change in inner.changes_since(turn) {
            if !change.changed_outside && put_back(&change).is_ok() {
                outcome.restored.push(change.path);
            } else {
                outcome.kept.push(change.path);
            }
        }
        if let Some(disk) = &inner.disk {
            for point in inner.points.iter().filter(|point| point.mark.turn > turn) {
                disk.forget(point.mark.turn);
            }
        }
        inner.points.retain(|point| point.mark.turn <= turn);
        outcome
    }
}

impl Inner {
    fn changes_since(&self, turn: u64) -> Vec<FileChange> {
        let mut found: BTreeMap<&PathBuf, FileChange> = BTreeMap::new();
        for point in self.points.iter().filter(|point| point.mark.turn > turn) {
            for (path, file) in &point.files {
                let change = found.entry(path).or_insert_with(|| FileChange {
                    path: path.clone(),
                    before: file.before.clone(),
                    after: file.before.clone(),
                    changed_outside: false,
                });
                change.changed_outside |= file.shared || change.after != file.before;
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
