//! Empty folders that take the place of what must not appear in a project while a fenced command runs. On Linux
//! only a path that is there can be closed, so what is missing is made for the time of the command.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

/// What `.git/commondir` says in a repository that shares its history with none: git reads it and goes on.
const SAME_FOLDER: &str = ".\n";

/// The stand-ins of one project. The last command that needs them takes them away.
pub(crate) struct StandIns {
    /// Names every stand-in, so that the next command clears what a killed one left. The lock on it tells
    /// whether another command still needs them.
    notes: File,
}

impl StandIns {
    /// Opens the notes of a project in `folder`, which no fenced command can write to.
    pub(crate) fn open(folder: &Path, root: &Path) -> io::Result<Self> {
        let name: String = root
            .as_os_str()
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        // A file name can be 255 letters long, and two projects may share one.
        let name = &name[name.len().saturating_sub(200)..];
        let notes = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(folder.join(name))?;
        let mut stand_ins = Self { notes };
        stand_ins.clear();
        stand_ins.notes.lock_shared()?;
        Ok(stand_ins)
    }

    /// Puts an empty folder at `path`.
    pub(crate) fn folder(&mut self, path: &Path) -> io::Result<()> {
        self.note(path)?;
        made(std::fs::create_dir(path))
    }

    /// Puts a `commondir` at `path` that changes nothing for git.
    pub(crate) fn common_folder(&mut self, path: &Path) -> io::Result<()> {
        self.note(path)?;
        // Written elsewhere first: git stops at an empty one.
        let draft = path.with_extension(std::process::id().to_string());
        std::fs::write(&draft, SAME_FOLDER)?;
        let placed = std::fs::hard_link(&draft, path);
        std::fs::remove_file(&draft)?;
        made(placed)
    }

    fn note(&mut self, path: &Path) -> io::Result<()> {
        self.notes.write_all(&[path.as_os_str().as_bytes(), b"\0"].concat())
    }

    /// Takes every noted stand-in away, unless another command needs them.
    fn clear(&mut self) {
        if self.notes.try_lock().is_err() {
            return;
        }
        let mut noted = Vec::new();
        let read = self
            .notes
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.notes.read_to_end(&mut noted));
        if read.is_err() {
            return;
        }
        for path in noted.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
            let path = OsString::from_vec(path.to_vec());
            let path = Path::new(&path);
            // A folder with something in it is not removed: it is not ours any more.
            if std::fs::remove_dir(path).is_err() && std::fs::read_to_string(path).is_ok_and(|text| text == SAME_FOLDER)
            {
                let _ = std::fs::remove_file(path);
            }
        }
        let _ = self.notes.set_len(0);
    }
}

impl Drop for StandIns {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Two commands may start at once, and one stand-in is enough for both.
fn made(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::StandIns;
    use std::path::PathBuf;

    fn place(name: &str) -> PathBuf {
        let place = std::env::temp_dir().join(format!("ez-stand-ins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        assert!(std::fs::create_dir_all(place.join("notes")).is_ok());
        assert!(std::fs::create_dir_all(place.join("project")).is_ok());
        place
    }

    #[test]
    fn the_last_command_takes_them_away() {
        let place = place("last");
        let (notes, root) = (place.join("notes"), place.join("project"));
        let missing = root.join(".husky");
        let open = || StandIns::open(&notes, &root).ok();
        let (mut first, mut second) = (open(), open());
        for one in [&mut first, &mut second] {
            assert!(one.as_mut().is_some_and(|one| one.folder(&missing).is_ok()));
        }
        drop(first);
        assert!(missing.is_dir(), "the second command still needs it");
        drop(second);
        assert!(!missing.exists());
        let _ = std::fs::remove_dir_all(&place);
    }

    #[test]
    fn what_a_killed_command_left_goes_with_the_next_one() {
        let place = place("killed");
        let (notes, root) = (place.join("notes"), place.join("project"));
        let common = root.join("commondir");
        let killed = StandIns::open(&notes, &root).ok().map(|mut one| {
            assert!(one.common_folder(&common).is_ok());
            // Closed without `drop`, as when the process ends at once.
            let copy = one.notes.try_clone();
            std::mem::forget(one);
            copy
        });
        assert_eq!(std::fs::read_to_string(&common).ok().as_deref(), Some(".\n"));
        if let Some(Ok(notes)) = killed {
            assert!(notes.unlock().is_ok());
        }
        drop(StandIns::open(&notes, &root));
        assert!(!common.exists());
        let _ = std::fs::remove_dir_all(&place);
    }

    #[test]
    fn a_folder_that_was_there_or_was_filled_stays() {
        let place = place("filled");
        let (notes, root) = (place.join("notes"), place.join("project"));
        let filled = root.join(".vscode");
        let stand_ins = StandIns::open(&notes, &root).ok().map(|mut one| {
            assert!(one.folder(&filled).is_ok());
            one
        });
        assert!(std::fs::write(filled.join("settings.json"), "{}").is_ok());
        drop(stand_ins);
        assert!(filled.join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&place);
    }
}
