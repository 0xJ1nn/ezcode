//! Keeps the contents of files a session changed, so a rewind also works after a restart.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::checkpoint::{Checkpoint, FileSnapshot, TurnMark};

static TEMP: AtomicU64 = AtomicU64::new(0);

/// A directory with one `turn-N.json` per turn and one file per distinct content.
#[derive(Debug, Clone)]
pub(crate) struct Snapshots {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Record {
    turn: u64,
    message_id: String,
    label: String,
    files: BTreeMap<PathBuf, [Option<String>; 2]>,
    /// The files another session may have changed too.
    #[serde(default)]
    shared: BTreeSet<PathBuf>,
}

impl Snapshots {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Writes a turn as it stands, replacing what was written of it before.
    pub(crate) fn save(&self, point: &Checkpoint) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut files = BTreeMap::new();
        for (path, snapshot) in &point.files {
            let names = [
                self.keep(snapshot.before.as_deref())?,
                self.keep(snapshot.after.as_deref())?,
            ];
            files.insert(path.clone(), names);
        }
        let shared = point.files.iter().filter(|(_, snapshot)| snapshot.shared);
        let record = Record {
            turn: point.mark.turn,
            message_id: point.mark.message_id.clone(),
            label: point.mark.label.clone(),
            files,
            shared: shared.map(|(path, _)| path.clone()).collect(),
        };
        self.write(&self.record(point.mark.turn), &record)
    }

    fn write(&self, path: &Path, record: &impl Serialize) -> std::io::Result<()> {
        let text = serde_json::to_string(record).map_err(std::io::Error::other)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let unique = TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!("{name}.tmp-{}-{unique}", std::process::id()));
        std::fs::write(&temp, text)?;
        std::fs::rename(temp, path)
    }

    /// Every turn on disk, oldest first. A turn that cannot be read in full is left out.
    pub(crate) fn load(&self) -> Vec<Checkpoint> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut points: Vec<Checkpoint> = entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "json"))
            .filter_map(|entry| self.read(&entry.path()))
            .collect();
        points.sort_by_key(|point| point.mark.turn);
        points
    }

    /// Forgets a turn that was rewound. Its contents stay, since other turns may share them.
    pub(crate) fn forget(&self, turn: u64) {
        let _ = std::fs::remove_file(self.record(turn));
    }

    fn record(&self, turn: u64) -> PathBuf {
        self.dir.join(format!("turn-{turn}.json"))
    }

    fn read(&self, path: &Path) -> Option<Checkpoint> {
        let record: Record = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let content = |name: Option<String>| match name {
            Some(name) => std::fs::read(self.dir.join(name)).ok().map(Some),
            None => Some(None),
        };
        let mut files = BTreeMap::new();
        for (path, [before, after]) in record.files {
            let snapshot = FileSnapshot {
                before: content(before)?,
                after: content(after)?,
                shared: record.shared.contains(&path),
            };
            files.insert(path, snapshot);
        }
        Some(Checkpoint {
            mark: TurnMark {
                turn: record.turn,
                message_id: record.message_id,
                label: record.label,
            },
            files,
        })
    }

    /// Stores one content under a name made from it, once.
    fn keep(&self, content: Option<&[u8]>) -> std::io::Result<Option<String>> {
        let Some(content) = content else {
            return Ok(None);
        };
        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        let hash = hasher.finish();
        for copy in 0_u32.. {
            let name = format!("{hash:016x}-{copy}");
            let path = self.dir.join(&name);
            match std::fs::read(&path) {
                Ok(kept) if kept == content => return Ok(Some(name)),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    std::fs::write(&path, content)?;
                    return Ok(Some(name));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_temporary_name_does_not_stop_a_save() {
        let dir = std::env::temp_dir().join(format!("ez-snapshots-tmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // `with_extension("tmp")` would write to `turn-1.tmp` for every turn.
        assert!(std::fs::create_dir_all(dir.join("turn-1.tmp")).is_ok());
        let snapshots = Snapshots::new(dir.clone());
        let mark = TurnMark {
            turn: 1,
            message_id: "m-1".to_owned(),
            label: "one".to_owned(),
        };
        assert!(
            snapshots
                .save(&Checkpoint {
                    mark,
                    files: BTreeMap::new()
                })
                .is_ok()
        );
        assert_eq!(snapshots.load().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
