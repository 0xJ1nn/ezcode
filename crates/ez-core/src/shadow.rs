//! What a command changed in the project, found by comparing the files before and after it.
//!
//! Git does the comparing, with a repository of `ez`'s own beside the sessions. The project's repository, if it has
//! one, is not touched, and a project without one works the same.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::checkpoint::FileSnapshot;

/// Larger files are left out, as the tools leave them out.
const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// How git writes the kind of a link, before and after a change.
const LINK_BEFORE: &str = ":120000";
const LINK_AFTER: &str = "120000";
/// Folders that are made by tools and can be made again, for projects that do not say so themselves.
const MADE: &str = "node_modules/\ntarget/\n.venv/\nvenv/\n__pycache__/\n.next/\n.gradle/\n.ez-tmp-*\n.*.ez-tmp-*\n";
/// How long a shadow nobody uses is kept.
const KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// The id git gives to a file that is not there.
const NONE: &str = "0000000000000000000000000000000000000000";

static TEMP: AtomicU64 = AtomicU64::new(0);

/// The project's files as they were at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tree(String);

/// Takes and compares moments of one project for one session.
#[derive(Debug, Clone)]
pub(crate) struct Shadow {
    /// The project directory.
    root: PathBuf,
    /// The repository beside the sessions, one per project.
    store: PathBuf,
    /// This session's list of what is in it.
    index: PathBuf,
}

impl Shadow {
    /// Opens the shadow of `cwd` below `dir`. `None` when git is not there or the folder cannot be used.
    pub(crate) async fn open(dir: &Path, cwd: &Path, session_id: &str) -> Option<Self> {
        let root = tokio::fs::canonicalize(cwd).await.ok()?;
        let mut hasher = DefaultHasher::new();
        root.hash(&mut hasher);
        let store = dir.join(format!("{:016x}.git", hasher.finish()));
        let shadow = Self {
            index: store.join(format!("index-{session_id}")),
            root,
            store,
        };
        if shadow.is_old() {
            // What it held was copied to the sessions that changed it, so it can be made anew.
            let _ = std::fs::remove_dir_all(&shadow.store);
        }
        if !shadow.store.join("HEAD").exists() {
            shadow.make(dir).await?;
        }
        if !shadow.index.exists() {
            // The list of an earlier session saves reading every file again.
            let _ = std::fs::copy(shadow.store.join("index-last"), &shadow.index);
        }
        Some(shadow)
    }

    /// Makes the repository aside and moves it into place, so that no other session finds half of one.
    async fn make(&self, dir: &Path) -> Option<()> {
        std::fs::create_dir_all(dir).ok()?;
        let aside = with_unique_suffix(&self.store, ".new");
        let made = Command::new("git")
            .args(["init", "-q", "--bare"])
            .arg(&aside)
            .output()
            .await;
        if !made.is_ok_and(|output| output.status.success()) {
            return None;
        }
        std::fs::create_dir_all(aside.join("info")).ok()?;
        std::fs::write(aside.join("info/exclude"), MADE).ok()?;
        if std::fs::rename(&aside, &self.store).is_err() {
            // Another session was faster, and its repository is the same.
            let _ = std::fs::remove_dir_all(&aside);
        }
        self.store.join("HEAD").exists().then_some(())
    }

    /// The project directory.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Whether nobody used it for a while.
    fn is_old(&self) -> bool {
        let used = std::fs::metadata(self.store.join("index-last")).and_then(|meta| meta.modified());
        used.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEEP))
    }

    /// The files as they are now.
    pub(crate) async fn take(&self) -> Option<Tree> {
        let listed = self
            .git(&["ls-files", "-z", "-m", "-o", "-d", "--exclude-standard"], None)
            .await?;
        let paths = listed.split(|byte| *byte == 0).filter(|path| !path.is_empty());
        let (mut changed, mut gone) = (Vec::new(), Vec::new());
        let mut folders = HashMap::new();
        for path in paths {
            let name = std::str::from_utf8(path).ok();
            // These went when their folder became a link. git would refuse to look behind it.
            if name.is_some_and(|name| self.is_behind_link(Path::new(name), &mut folders)) {
                gone.extend_from_slice(path);
                gone.push(0);
                continue;
            }
            let small = name
                .and_then(|path| std::fs::symlink_metadata(self.root.join(path)).ok())
                .is_none_or(|meta| meta.len() <= MAX_BYTES);
            // A folder in the list is a repository inside the project, which looks after itself.
            if small && !path.ends_with(b"/") {
                changed.extend_from_slice(path);
                changed.push(0);
            }
        }
        if !gone.is_empty() {
            let remove = ["update-index", "-z", "--force-remove", "--stdin"];
            self.git(&remove, Some(&gone)).await?;
        }
        if !changed.is_empty() {
            // A folder can have become a file or a link, and the other way round.
            let update = ["update-index", "-z", "--add", "--remove", "--replace", "--stdin"];
            self.git(&update, Some(&changed)).await?;
        }
        // Copied aside first, since a session that starts now may read it.
        let aside = with_unique_suffix(&self.index, ".copy");
        if std::fs::copy(&self.index, &aside).is_ok() {
            let _ = std::fs::rename(&aside, self.store.join("index-last"));
        }
        let tree = String::from_utf8(self.git(&["write-tree"], None).await?).ok()?;
        Some(Tree(tree.trim().to_owned()))
    }

    /// Whether a folder on the way to `path` is a link. `known` holds the answers for the folders asked about before.
    fn is_behind_link(&self, path: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
        let Some(folder) = path.parent().filter(|folder| !folder.as_os_str().is_empty()) else {
            return false;
        };
        if let Some(answer) = known.get(folder) {
            return *answer;
        }
        let answer = self.root.join(folder).is_symlink() || self.is_behind_link(folder, known);
        known.insert(folder.to_owned(), answer);
        answer
    }

    /// Every file that differs between two moments, with what it held at each.
    pub(crate) async fn changes(&self, before: &Tree, after: &Tree) -> Vec<(PathBuf, FileSnapshot)> {
        if before == after {
            return Vec::new();
        }
        let diff = ["diff-tree", "-r", "-z", "--no-renames", "--raw", &before.0, &after.0];
        let Some(raw) = self.git(&diff, None).await else {
            return Vec::new();
        };
        let raw = String::from_utf8_lossy(&raw).into_owned();
        // `:mode mode id id kind`, then the path, each ended by a zero byte.
        let mut fields = raw.split('\0');
        let mut found = Vec::new();
        while let (Some(what), Some(path)) = (fields.next(), fields.next()) {
            let ids: Vec<&str> = what.split(' ').collect();
            if let [was, is, before, after, _] = ids[..] {
                let link = was == LINK_BEFORE || is == LINK_AFTER;
                found.push((self.root.join(path), before.to_owned(), after.to_owned(), link));
            }
        }
        let ids = found
            .iter()
            .flat_map(|(_, before, after, _)| [before.as_str(), after.as_str()]);
        let contents = self.contents(ids.filter(|id| *id != NONE)).await;
        let snapshots = found.into_iter().map(|(path, before, after, link)| {
            let snapshot = FileSnapshot {
                before: contents.get(&before).cloned(),
                after: contents.get(&after).cloned(),
                // For a link git keeps the target's name, which must not be put back as text.
                shared: link,
            };
            (path, snapshot)
        });
        snapshots.collect()
    }

    async fn contents(&self, ids: impl Iterator<Item = &str>) -> HashMap<String, Vec<u8>> {
        let asked: String = ids.map(|id| format!("{id}\n")).collect();
        let Some(answer) = self.git(&["cat-file", "--batch"], Some(asked.as_bytes())).await else {
            return HashMap::new();
        };
        let mut contents = HashMap::new();
        let mut rest = answer.as_slice();
        // `id blob size`, a new line, the content and another new line.
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            let head = String::from_utf8_lossy(&rest[..end]).into_owned();
            let mut words = head.split(' ');
            let (Some(id), Some("blob"), Some(size)) = (words.next(), words.next(), words.next()) else {
                rest = &rest[end + 1..];
                continue;
            };
            let size: usize = size.parse().unwrap_or(0);
            let Some(content) = rest.get(end + 1..end + 1 + size) else {
                break;
            };
            contents.insert(id.to_owned(), content.to_vec());
            rest = rest.get(end + 2 + size..).unwrap_or_default();
        }
        contents
    }

    async fn git(&self, args: &[&str], input: Option<&[u8]>) -> Option<Vec<u8>> {
        let mut command = Command::new("git");
        command
            .args([
                "-c",
                "core.autocrlf=false",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.quotePath=false",
            ])
            .args(args)
            .current_dir(&self.root)
            .env("GIT_DIR", &self.store)
            .env("GIT_WORK_TREE", &self.root)
            .env("GIT_INDEX_FILE", &self.index)
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command.spawn().ok()?;
        let mut stdin = child.stdin.take();
        let write = async {
            if let (Some(stdin), Some(input)) = (&mut stdin, input) {
                let _ = stdin.write_all(input).await;
            }
            drop(stdin);
        };
        // Both at once: git answers while it still reads.
        let ((), output) = tokio::join!(write, child.wait_with_output());
        let output = output.ok()?;
        output.status.success().then_some(output.stdout)
    }
}

/// A name beside `path` with a suffix that no concurrent call shares.
fn with_unique_suffix(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let unique = TEMP.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!("{name}{suffix}-{}-{unique}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sessions_that_start_at_the_same_time_all_get_a_shadow() {
        let dir = std::env::temp_dir().join(format!("ez-shadow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(dir.join("project/node_modules")).is_ok());
        for file in ["a.txt", "node_modules/b.txt"] {
            assert!(std::fs::write(dir.join("project").join(file), "text").is_ok());
        }
        let (state, project) = (dir.join("shadow"), dir.join("project"));
        let look = |id: &'static str| {
            let (state, project) = (&state, &project);
            async move { Shadow::open(state, project, id).await?.take().await }
        };
        let (one, two, three, four) = tokio::join!(look("1"), look("2"), look("3"), look("4"));
        assert!(one.is_some());
        assert_eq!([&two, &three, &four], [&one; 3]);
        let left = std::fs::read_dir(&state).map(|entries| entries.flatten().count());
        assert_eq!(left.ok(), Some(1), "nothing is left of the ones that came second");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn session_ids_with_a_dot_do_not_share_a_temporary_index() {
        let dir = std::env::temp_dir().join(format!("ez-shadow-dots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(dir.join("project")).is_ok());
        assert!(std::fs::write(dir.join("project/a.txt"), "text").is_ok());
        let (state, project) = (dir.join("shadow"), dir.join("project"));
        let first = Shadow::open(&state, &project, "s-1.foo").await;
        assert!(first.is_some());
        let store = std::fs::read_dir(&state)
            .ok()
            .and_then(|mut entries| entries.next())
            .and_then(Result::ok)
            .map(|entry| entry.path());
        let Some(store) = store else {
            return;
        };
        // Both `index-s-1.foo` and `index-s-1.bar` would use `index-s-1.copy` with `with_extension`.
        assert!(std::fs::create_dir(store.join("index-s-1.copy")).is_ok());
        let (foo, bar) = tokio::join!(
            async { Shadow::open(&state, &project, "s-1.foo").await?.take().await },
            async { Shadow::open(&state, &project, "s-1.bar").await?.take().await },
        );
        assert!(foo.is_some() && bar.is_some());
        assert!(store.join("index-last").exists(), "the index was copied aside");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
