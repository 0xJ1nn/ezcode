//! The changes of a session as the diff viewer shows them, and where the viewer stands.

use std::collections::BTreeSet;

use ez_protocol::ChangedFile;
use serde::{Deserialize, Serialize};

/// One changed file with its difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    /// Path, kind and counts.
    pub file: ChangedFile,
    /// Unified diff hunks, without file headers.
    pub diff: String,
    /// Whether something other than the session changed it since.
    pub changed_outside: bool,
}

/// The diff viewer of one session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Every changed file.
    pub files: Vec<FileDiff>,
    /// The file that is open.
    pub open: usize,
    /// Rows of it above the first one shown.
    pub top: usize,
    /// Goes up with every new list of files, so what was made from an old one is told from it.
    pub version: u64,
    /// Files the user has gone through and is happy with. Only a mark; it changes nothing on disk.
    pub approved: BTreeSet<String>,
}

impl Changes {
    /// Takes in the files as they are now. The open file stays open, and a mark on a file that
    /// changed since is taken off.
    pub fn update(&mut self, files: Vec<FileDiff>) {
        let same = |path: &str| {
            let diff = |list: &[FileDiff]| {
                let found = list.iter().find(|entry| entry.file.path == path);
                found.map(|entry| entry.diff.clone())
            };
            diff(&self.files) == diff(&files)
        };
        let approved: BTreeSet<String> = self.approved.iter().filter(|path| same(path)).cloned().collect();
        let open = self.files.get(self.open).map(|entry| entry.file.path.clone());
        let index = files.iter().position(|entry| Some(&entry.file.path) == open.as_ref());
        if index.is_none() {
            self.top = 0;
        }
        self.open = index.unwrap_or(0);
        self.approved = approved;
        self.files = files;
        self.version += 1;
    }

    /// The file that is open.
    pub fn current(&self) -> Option<&FileDiff> {
        self.files.get(self.open)
    }

    /// Opens another file at its start.
    pub fn show(&mut self, index: usize) {
        if index < self.files.len() {
            self.open = index;
            self.top = 0;
        }
    }

    /// Goes on to the next file, after the last to the first.
    pub fn next_file(&mut self) {
        if !self.files.is_empty() {
            self.show((self.open + 1) % self.files.len());
        }
    }

    /// Marks the open file as gone through, or takes the mark off.
    pub fn toggle_approved(&mut self) {
        let Some(path) = self.current().map(|entry| entry.file.path.clone()) else {
            return;
        };
        if !self.approved.remove(&path) {
            self.approved.insert(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Changes, FileDiff};
    use ez_protocol::{ChangedFile, FileKind};

    fn file(path: &str, diff: &str) -> FileDiff {
        FileDiff {
            file: ChangedFile {
                path: path.to_owned(),
                kind: FileKind::Modified,
                added: 1,
                removed: 0,
            },
            diff: diff.to_owned(),
            changed_outside: false,
        }
    }

    #[test]
    fn the_open_file_stays_and_a_mark_goes_when_the_file_changes() {
        let mut changes = Changes::default();
        changes.update(vec![file("a", "1"), file("b", "1")]);
        changes.toggle_approved();
        changes.next_file();
        changes.toggle_approved();
        changes.update(vec![file("0", "1"), file("a", "2"), file("b", "1")]);
        assert_eq!(changes.current().map(|entry| entry.file.path.as_str()), Some("b"));
        assert_eq!(changes.approved.iter().collect::<Vec<_>>(), ["b"]);
        changes.next_file();
        assert_eq!(changes.open, 0);
        changes.update(Vec::new());
        assert!(changes.current().is_none());
        changes.next_file();
    }
}
