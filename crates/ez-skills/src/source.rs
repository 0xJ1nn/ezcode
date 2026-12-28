//! Where a skill is installed from: a git repository, fetched at one commit without running anything in it.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::find::{Skill, find_skills, skill_folders};
use crate::install::InstallError;

/// The ways to a repository git may use. Its others are unencrypted, or run a program named in the address.
const WAYS: &str = "https:ssh:file";
/// Variables that would point git at a repository of the user.
const ELSEWHERE: [&str; 4] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY"];

/// A repository with skills, and the branch, tag or commit to take them from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Address {
    /// What git is given.
    pub url: String,
    /// The branch, tag or commit. The repository's own choice when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl Address {
    /// Reads `owner/repo`, which means GitHub, or anything git takes, with `#branch`, `#tag` or `#commit` after it.
    pub fn read(text: &str) -> Result<Self, InstallError> {
        let (url, at) = match text.rsplit_once('#') {
            Some((url, at)) => (url, Some(at.to_owned())),
            None => (text, None),
        };
        // Git would read these as options.
        let is_option = |word: &str| word.is_empty() || word.starts_with('-');
        if is_option(url) || at.as_deref().is_some_and(is_option) {
            return Err(InstallError::Address(text.to_owned()));
        }
        let fits = |part: &str| {
            let is_name = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.');
            !part.is_empty() && !part.starts_with('.') && part.chars().all(is_name)
        };
        let url = match url.split_once('/') {
            Some((owner, repo)) if fits(owner) && fits(repo) => format!("https://github.com/{owner}/{repo}"),
            // Git runs in another folder, where a path like this would lead elsewhere.
            _ if url.starts_with('.') => {
                let folder = Path::new(url)
                    .canonicalize()
                    .map_err(InstallError::at(Path::new(url)))?;
                folder.display().to_string()
            }
            _ => url.to_owned(),
        };
        Ok(Self { url, at })
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.url)?;
        self.at.iter().try_for_each(|at| write!(out, "#{at}"))
    }
}

/// A repository as it was at one commit, in a folder that goes away with this value.
#[derive(Debug)]
pub struct Checkout {
    /// Where it comes from.
    pub address: Address,
    /// The commit it is at.
    pub commit: String,
    folder: OwnFolder,
}

impl Checkout {
    /// Fetches one commit.
    pub fn fetch(address: Address) -> Result<Self, InstallError> {
        let folder = OwnFolder::new()?;
        let source = folder.0.join("source");
        // Without a template no hook of the user is there either.
        git(&folder.0, &["init", "--quiet", "--template=", "source"], "")?;
        let at = address.at.as_deref().unwrap_or("HEAD");
        let fetch = ["fetch", "--quiet", "--depth=1", "--no-tags", "--", &address.url, at];
        git(&source, &fetch, "")?;
        git(&source, &["checkout", "--quiet", "FETCH_HEAD"], "")?;
        let commit = git(&source, &["rev-parse", "HEAD"], "")?.trim().to_owned();
        Ok(Self {
            address,
            commit,
            folder,
        })
    }

    /// The skills in it.
    pub fn skills(&self) -> Vec<Skill> {
        let source = self.folder();
        let mut folders = vec![source.clone()];
        folders.extend(skill_folders(&source, None, None));
        find_skills(&folders)
    }

    /// Where its files are until this value goes away.
    pub fn folder(&self) -> PathBuf {
        self.folder.0.join("source")
    }
}

/// Runs git in `folder` with `input`, and gives what it printed.
pub(crate) fn git(folder: &Path, arguments: &[&str], input: &str) -> Result<String, InstallError> {
    let mut command = Command::new("git");
    command
        // Files arrive as they are in the repository, and no hook runs.
        .args(["-c", "core.hooksPath=/dev/null", "-c", "core.autocrlf=false"])
        .args(arguments)
        .current_dir(folder)
        .env("GIT_ALLOW_PROTOCOL", WAYS)
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        // A repository around `folder`, such as the user's dotfiles, has no say.
        .env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap_or(folder))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in ELSEWHERE {
        command.env_remove(name);
    }
    let mut child = command.spawn().map_err(InstallError::NoGit)?;
    if let Some(mut stdin) = child.stdin.take() {
        // Git may end without reading all of it, and then says why.
        let _ = stdin.write_all(input.as_bytes());
    }
    let done = child.wait_with_output().map_err(InstallError::NoGit)?;
    // `git diff` ends with 1 when there are differences.
    let is_difference = arguments.first() == Some(&"diff") && done.status.code() == Some(1);
    if !done.status.success() && !is_difference {
        let why = String::from_utf8_lossy(&done.stderr);
        return Err(InstallError::Git(why.trim().to_owned()));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// A folder of its own among the temporary ones, deleted with this value.
#[derive(Debug)]
pub(crate) struct OwnFolder(pub(crate) PathBuf);

impl OwnFolder {
    pub(crate) fn new() -> Result<Self, InstallError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ez-skills-{}-{number}", std::process::id()));
        // Refuses one that is there, which someone else could have prepared.
        let made = std::fs::create_dir(&path).and_then(|()| path.canonicalize());
        made.map(Self).map_err(InstallError::at(&path))
    }
}

impl Drop for OwnFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::Address;

    #[test]
    fn an_address_is_short_for_github_or_goes_to_git_as_it_is() {
        let read = |text: &str| Address::read(text).ok().map(|address| (address.url, address.at));
        let some = |url: &str, at: Option<&str>| Some((url.to_owned(), at.map(str::to_owned)));
        assert_eq!(read("owner/repo"), some("https://github.com/owner/repo", None));
        assert_eq!(
            read("owner/repo#v1.2"),
            some("https://github.com/owner/repo", Some("v1.2"))
        );
        let here = std::path::Path::new(".").canonicalize().unwrap_or_default();
        assert_eq!(read("."), some(&here.display().to_string(), None));
        assert_eq!(read("git@host:a/b.git#main"), some("git@host:a/b.git", Some("main")));
        for refused in ["", "./not-there", "--upload-pack=x", "owner/repo#", "owner/repo#--x"] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }
}
