//! What a closed window leaves for the next one, kept in a file so it outlives the server too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One session nobody looks at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Kept {
    /// The folder it works in.
    pub(super) cwd: PathBuf,
    /// What was being written for it.
    pub(super) draft: String,
    /// Messages it still has to send.
    pub(super) queue: Vec<String>,
    /// Whether the next window in its folder opens it by itself: it had work left, or it is nowhere else.
    pub(super) opens: bool,
}

/// The sessions nobody looks at, by id.
#[derive(Debug, Default)]
pub(super) struct Shelf {
    path: Option<PathBuf>,
    kept: BTreeMap<String, Kept>,
}

impl Shelf {
    /// Reads the shelf at `path`. Without a path it lasts as long as the process.
    pub(super) fn open(path: Option<PathBuf>) -> Self {
        let text = path.as_deref().and_then(|path| std::fs::read_to_string(path).ok());
        let kept = text.and_then(|text| serde_json::from_str(&text).ok());
        Self {
            path,
            kept: kept.unwrap_or_default(),
        }
    }

    pub(super) fn put(&mut self, id: String, kept: Kept) {
        self.kept.insert(id, kept);
        self.save();
    }

    pub(super) fn get(&self, id: &str) -> Option<&Kept> {
        self.kept.get(id)
    }

    pub(super) fn take(&mut self, id: &str) -> Option<Kept> {
        let kept = self.kept.remove(id)?;
        self.save();
        Some(kept)
    }

    /// The sessions a new window in `cwd` opens by itself.
    pub(super) fn left_in(&self, cwd: &Path) -> Vec<String> {
        let left = self.kept.iter().filter(|(_, kept)| kept.opens && kept.cwd == cwd);
        left.map(|(id, _)| id.clone()).collect()
    }

    /// Writes a new file and puts it in place of the old one, so a crash leaves one or the other.
    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let next = path.with_extension("next");
        let written = serde_json::to_vec(&self.kept)
            .map_err(std::io::Error::from)
            .and_then(|text| std::fs::write(&next, text))
            .and_then(|()| std::fs::rename(&next, path));
        if let Err(error) = written {
            eprintln!("cannot write {}: {error}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Kept, Shelf};

    #[test]
    fn what_was_left_is_there_after_a_restart_and_only_once() {
        let path = std::env::temp_dir().join(format!("ez-shelf-{}.json", std::process::id()));
        let kept = |cwd: &str, opens| Kept {
            cwd: cwd.into(),
            draft: "half a sent".to_owned(),
            queue: vec!["next".to_owned()],
            opens,
        };
        let mut shelf = Shelf::open(Some(path.clone()));
        shelf.put("a".to_owned(), kept("/work", true));
        shelf.put("b".to_owned(), kept("/work", false));
        shelf.put("c".to_owned(), kept("/else", true));

        let mut shelf = Shelf::open(Some(path.clone()));
        assert_eq!(shelf.left_in("/work".as_ref()), ["a"]);
        assert_eq!(shelf.take("a"), Some(kept("/work", true)));
        assert_eq!(shelf.take("a"), None);
        assert!(Shelf::open(Some(path.clone())).left_in("/work".as_ref()).is_empty());
        let _ = std::fs::remove_file(path);
    }
}
