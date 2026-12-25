//! What the sessions beside each other change at the same time, so that a command does not get another
//! session's work as its own.
//!
//! What a command changed is found by comparing the project before and after it, and that finds everything
//! that changed meanwhile. An edit of another session is known by its file and content, and is left out. When
//! two commands overlap nobody can tell whose a change is, so it is marked, and a rewind leaves it alone.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::checkpoint::{FileSnapshot, normal_key};
use crate::shadow::{Shadow, Tree};

/// The work of all sessions of one store, as far as a command that still runs needs it. A clone is the same list.
#[derive(Debug, Clone, Default)]
pub(crate) struct Neighbours {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug, Default)]
struct Inner {
    /// Counts up with everything that happens, so two moments can be put in order.
    clock: u64,
    works: Vec<Work>,
}

#[derive(Debug, Clone)]
struct Work {
    /// When it began, which no other work shares.
    began: u64,
    ended: Option<u64>,
    what: What,
}

#[derive(Debug, Clone)]
enum What {
    Edit(FileEdit),
    Command(CommandRun),
}

#[derive(Debug, Clone)]
struct FileEdit {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
struct CommandRun {
    root: PathBuf,
    /// The files just before it ran, and when that was.
    before: Option<(u64, Tree)>,
    after: Option<Tree>,
}

/// A file that is being changed, until this is dropped.
#[derive(Debug)]
pub(crate) struct RunningEdit {
    neighbours: Neighbours,
    began: u64,
    path: PathBuf,
}

/// A command that runs, until this is dropped.
#[derive(Debug)]
pub(crate) struct RunningCommand {
    neighbours: Neighbours,
    began: u64,
}

/// What other sessions did while a command ran.
#[derive(Debug, Default)]
struct Meanwhile {
    /// Edits, oldest first, and whether each one is done.
    edits: Vec<(FileEdit, bool)>,
    /// Commands: where each one ran, and the files when both began to run and when the first of the two was done.
    commands: Vec<(PathBuf, Tree, Tree)>,
}

impl Neighbours {
    /// Tells the others that a file is about to change. Call off the runtime; it reads the file.
    pub(crate) fn edit(&self, path: &Path) -> RunningEdit {
        let path = normal_key(path);
        let edit = FileEdit {
            path: path.to_path_buf(),
            before: std::fs::read(&path).ok(),
            after: None,
        };
        RunningEdit {
            neighbours: self.clone(),
            began: self.lock().begin(What::Edit(edit)),
            path,
        }
    }

    /// Tells the others that a command is about to run in `root`. `look` returns the files as they are before it.
    pub(crate) async fn command(
        &self,
        root: PathBuf,
        look: impl Future<Output = Option<Tree>>,
    ) -> Option<RunningCommand> {
        let run = CommandRun {
            root,
            before: None,
            after: None,
        };
        let running = RunningCommand {
            neighbours: self.clone(),
            began: self.lock().begin(What::Command(run)),
        };
        let tree = look.await?;
        let mut inner = self.lock();
        let now = inner.tick();
        if let Some(run) = inner.run(running.began) {
            run.before = Some((now, tree));
        }
        drop(inner);
        Some(running)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for RunningEdit {
    fn drop(&mut self) {
        let now = std::fs::read(&self.path).ok();
        let mut inner = self.neighbours.lock();
        inner.works.retain_mut(|work| match &mut work.what {
            What::Edit(edit) if work.began == self.began => {
                edit.after = now.clone();
                edit.before != edit.after
            }
            What::Edit(_) | What::Command(_) => true,
        });
        inner.end(self.began);
    }
}

impl Drop for RunningCommand {
    fn drop(&mut self) {
        self.neighbours.lock().end(self.began);
    }
}

impl RunningCommand {
    /// What the command changed, now that it is done and the files are as in `after`.
    pub(crate) async fn changes(self, shadow: &Shadow, after: Tree) -> Vec<(PathBuf, FileSnapshot)> {
        let Some((before, meanwhile)) = self.neighbours.lock().finish(self.began, &after) else {
            return Vec::new();
        };
        let mut unclear = HashSet::new();
        let mut unclear_below = Vec::new();
        for (root, from, to) in meanwhile.commands {
            if root == shadow.root() {
                unclear.extend(shadow.changes(&from, &to).await.into_iter().map(|(path, _)| path));
            } else {
                // The files of another folder are in another shadow, which cannot be compared with this one.
                unclear_below.push(root);
            }
        }
        let mut own = shadow.changes(&before, &after).await;
        own.retain_mut(|(path, change)| {
            let mut edits = meanwhile.edits.iter().filter(|(edit, _)| edit.is_of(path)).peekable();
            let first = edits.peek().map(|(edit, _)| edit.before.clone());
            if let (Some(before), Some((last, true))) = (&first, edits.last())
                && *before == change.before
                && last.after == change.after
            {
                return false;
            }
            // A link stays shared: what git keeps of it is a name and not a content.
            change.shared |=
                first.is_some() || unclear.contains(path) || unclear_below.iter().any(|root| path.starts_with(root));
            true
        });
        own
    }
}

impl FileEdit {
    /// Whether this edit was of the file at `path`, which has no links in it except perhaps the file itself.
    fn is_of(&self, path: &Path) -> bool {
        let folder = self.path.parent().and_then(|folder| folder.canonicalize().ok());
        let named = folder
            .zip(self.path.file_name())
            .map(|(folder, name)| folder.join(name));
        named.is_some_and(|named| named == path) || self.path.canonicalize().is_ok_and(|real| real == path)
    }
}

impl Inner {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn begin(&mut self, what: What) -> u64 {
        let began = self.tick();
        self.works.push(Work {
            began,
            ended: None,
            what,
        });
        began
    }

    fn run(&mut self, began: u64) -> Option<&mut CommandRun> {
        let work = self.works.iter_mut().find(|work| work.began == began)?;
        match &mut work.what {
            What::Command(run) => Some(run),
            What::Edit(_) => None,
        }
    }

    /// Ends a work, and forgets what no command that still runs can have overlapped with.
    fn end(&mut self, began: u64) {
        let now = self.tick();
        if let Some(work) = self.works.iter_mut().find(|work| work.began == began) {
            work.ended.get_or_insert(now);
        }
        let running = self.works.iter().filter(|work| work.ended.is_none());
        let commands = running.filter(|work| matches!(work.what, What::Command(_)));
        let oldest = commands.map(|work| work.began).min();
        self.works
            .retain(|work| work.ended.is_none_or(|end| oldest.is_some_and(|oldest| end > oldest)));
    }

    /// Ends a command, and returns the files before it and what the others did since.
    fn finish(&mut self, began: u64, after: &Tree) -> Option<(Tree, Meanwhile)> {
        let run = self.run(began)?;
        run.after = Some(after.clone());
        let (ran, before) = run.before.clone()?;
        let mut meanwhile = Meanwhile::default();
        for work in self.works.iter().filter(|work| work.began != began) {
            match &work.what {
                // It may have been written while the files before the command were still being read.
                What::Edit(edit) if work.ended.is_none_or(|end| end > began) => {
                    meanwhile.edits.push((edit.clone(), work.ended.is_some()));
                }
                What::Command(other) if work.ended.is_none_or(|end| end > ran) => {
                    let Some((other_ran, other_before)) = &other.before else {
                        continue;
                    };
                    let from = if *other_ran > ran { other_before } else { &before };
                    let to = other.after.as_ref().unwrap_or(after);
                    meanwhile.commands.push((other.root.clone(), from.clone(), to.clone()));
                }
                What::Edit(_) | What::Command(_) => {}
            }
        }
        self.end(began);
        Some((before, meanwhile))
    }
}
