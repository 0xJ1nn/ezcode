//! The view of the side panel with the files of the project. A folder opens and closes, a file that changed shows
//! what changed, and any other opens in your editor.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use rune::{El, ScrollSpec, Transition, Tx, col, icon, row, text};

use crate::icons;
use crate::look::{Look, SMALL, lies};
use crate::parts::{ICON, body};
use crate::window::Window;

/// The height of a line, and how much further in each folder is.
const LINE: f32 = 28.0;
const STEP: f32 = 16.0;

/// The files of a project, and which folders are open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    /// The path of each file from the project's folder, in order. Nothing until they were read.
    files: Option<Vec<String>>,
    /// The folders that are open.
    open: HashSet<String>,
}

/// A path the server sent, with the forward slashes the tree and the conversation use.
pub(crate) fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// One line of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: String,
    depth: usize,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Open,
    Closed,
    File,
}

impl Tree {
    /// Takes in the files. The first time, the folders in which something changed are open.
    pub fn fill(&mut self, files: Vec<String>, changed: &[String]) {
        if self.files.is_none() {
            let folders = changed
                .iter()
                .flat_map(|path| path.match_indices('/').map(|(at, _)| path[..at].to_owned()));
            self.open.extend(folders);
        }
        self.files = Some(files);
    }

    fn turn(&mut self, folder: &str) {
        if !self.open.remove(folder) {
            self.open.insert(folder.to_owned());
        }
    }

    /// The lines that show: in each folder its folders first, then its files.
    fn entries(&self) -> Vec<Entry> {
        let mut all = Vec::new();
        if let Some(files) = &self.files {
            self.enter(files, "", 0, &mut all);
        }
        all
    }

    /// Adds what lies in the folder that all of `files` begin with. The files of a folder stand together, so a
    /// closed one is stepped over in one go.
    fn enter(&self, files: &[String], folder: &str, depth: usize, all: &mut Vec<Entry>) {
        let mut plain = Vec::new();
        let mut rest = files;
        while let Some(first) = rest.first() {
            let Some(end) = first[folder.len()..].find('/') else {
                plain.push(first);
                rest = &rest[1..];
                continue;
            };
            let inner = &first[..=folder.len() + end];
            let (inside, after) =
                rest.split_at(rest.partition_point(|path| path.as_str() < inner || path.starts_with(inner)));
            let path = &inner[..inner.len() - 1];
            let is_open = self.open.contains(path);
            all.push(Entry {
                path: path.to_owned(),
                depth,
                kind: if is_open { Kind::Open } else { Kind::Closed },
            });
            if is_open {
                self.enter(inside, inner, depth + 1, all);
            }
            rest = after;
        }
        all.extend(plain.into_iter().map(|path| Entry {
            path: path.clone(),
            depth,
            kind: Kind::File,
        }));
    }
}

impl Window {
    fn press_file(&mut self, path: &str, tx: &mut Tx) {
        if self.changed().iter().any(|file| file.path == path) {
            self.open_file(path.to_owned());
            return;
        }
        let folder = self.live.as_ref().and_then(|live| live.found(self.shown.as_deref()?));
        let Some(folder) = folder.map(|one| PathBuf::from(&one.folder)) else {
            return;
        };
        // A path from the server has forward slashes on every system.
        let file = path.split('/').fold(folder, |all, part| all.join(part));
        if let Err(error) = edit(&file) {
            self.say(format!("{path} could not be opened: {error}"), true, tx);
        }
    }
}

/// Opens a file in the system's editor for text. Its own program is not asked for: that could run the file.
fn edit(file: &Path) -> io::Result<()> {
    let mut editor = if cfg!(target_os = "macos") {
        let mut open = Command::new("/usr/bin/open");
        open.arg("-t");
        open
    } else if cfg!(windows) {
        Command::new("notepad.exe")
    } else {
        return Err(io::Error::other("no editor is known on this system"));
    };
    let mut started = editor
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Waits for it apart, so it does not stay behind as a process that nobody asks about.
    std::thread::spawn(move || started.wait());
    Ok(())
}

/// The view.
pub fn files(window: &Window, look: &Look) -> El {
    let entries: Rc<[Entry]> = window.tale.tree.entries().into();
    let look = *look;
    let all = if entries.is_empty() && window.tale.tree.files.is_some() {
        col()
            .w_full()
            .grow(1.0)
            .min_h(160.0)
            .center()
            .gap(8.0)
            .child(icon(&icons::FOLDER, ICON).color(look.mut_))
            .child(body("There are no files here yet.", look.mut_))
    } else {
        let keys = Rc::clone(&entries);
        col().role("tree").label("Files").w_full().virtual_rows(
            entries.len(),
            LINE,
            move |_: &Window, at| keys.get(at).map(|entry| entry.path.clone()).unwrap_or_default().into(),
            move |window: &Window, at| {
                let one = entries.get(at);
                one.map_or_else(rune::el, |one| entry(one, window, &look))
                    .transition(Transition::none())
            },
        )
    };
    col()
        .key("files")
        .role("tabpanel")
        .label("Files")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .scroll(ScrollSpec::default())
        .child(col().w_full().grow(1.0).px(8.0).pt(12.0).pb(16.0).child(all))
}

fn entry(entry: &Entry, window: &Window, look: &Look) -> El {
    let path = entry.path.clone();
    let name = path.rsplit_once('/').map_or(path.as_str(), |(_, name)| name).to_owned();
    let line = row()
        .key(format!("tree-{path}"))
        .role("treeitem")
        .label(name.clone())
        .focusable(true)
        .w_full()
        .h(LINE)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill);
    let line = match entry.kind {
        Kind::Open | Kind::Closed => line
            .expanded(entry.kind == Kind::Open)
            .child(icon(&icons::FOLDER, ICON).color(look.mut_))
            .child(body(name, look.ink).truncate().grow(1.0))
            .on_press(move |window: &mut Window| window.tale.tree.turn(&path)),
        Kind::File => {
            let line = line
                .child(icon(&icons::FILE, ICON).color(look.mut_))
                .child(body(name, look.ink).truncate().grow(1.0));
            let line = match window.changed().iter().find(|file| file.path == path) {
                Some(file) => {
                    let word = if file.is_new { "New" } else { "Changed" };
                    line.child(text(word).font(SMALL).color(look.mut_))
                }
                None => line,
            };
            line.on_press(move |window: &mut Window, tx: &mut Tx| window.press_file(&path, tx))
        }
    };
    row().w_full().pl(entry.depth as f32 * STEP).child(line)
}

#[cfg(test)]
mod tests {
    use super::{Kind, Tree};

    fn shown(tree: &Tree) -> Vec<(String, usize, Kind)> {
        let entries = tree.entries().into_iter();
        entries.map(|one| (one.path, one.depth, one.kind)).collect()
    }

    #[test]
    fn a_path_from_windows_is_shown_with_forward_slashes() {
        assert_eq!(super::slashed(r"src\live\main.rs"), "src/live/main.rs");
        assert_eq!(super::slashed("src/main.rs"), "src/main.rs");
    }

    #[test]
    fn folders_come_first_and_open_one_by_one() {
        let files = ["Cargo.toml", "src-old/a.rs", "src/live/b.rs", "src/main.rs", "zoo.md"];
        let mut tree = Tree::default();
        assert_eq!(tree.entries(), []);
        let changed = ["src/main.rs".to_owned()];
        tree.fill(files.map(str::to_owned).into(), &changed);
        let entry = |path: &str, depth, kind| (path.to_owned(), depth, kind);
        assert_eq!(
            shown(&tree),
            [
                entry("src-old", 0, Kind::Closed),
                entry("src", 0, Kind::Open),
                entry("src/live", 1, Kind::Closed),
                entry("src/main.rs", 1, Kind::File),
                entry("Cargo.toml", 0, Kind::File),
                entry("zoo.md", 0, Kind::File),
            ]
        );
        tree.turn("src/live");
        assert!(shown(&tree).contains(&entry("src/live/b.rs", 2, Kind::File)));
        tree.turn("src");
        assert_eq!(shown(&tree).len(), 4);
        tree.fill(vec!["new.rs".to_owned()], &changed);
        assert_eq!(shown(&tree), [entry("new.rs", 0, Kind::File)]);
    }
}
