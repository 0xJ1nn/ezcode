//! The git branch a folder is on, read from the repository's own files so it costs nothing to ask.

use std::path::{Path, PathBuf};

use ez_protocol::repository::is_repository;

/// The branch, or the start of the commit when none is checked out. `None` outside a repository.
pub fn branch(folder: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir(folder)?.join("HEAD")).ok()?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: ") {
        Some(name) => name.strip_prefix("refs/heads/").unwrap_or(name).to_owned(),
        None => head.chars().take(7).collect(),
    })
}

/// In a worktree or a submodule `.git` is a file that names the real place.
fn git_dir(folder: &Path) -> Option<PathBuf> {
    let git = folder.ancestors().find(|dir| is_repository(dir))?.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let link = std::fs::read_to_string(&git).ok()?;
    let place = link.trim().strip_prefix("gitdir: ")?;
    Some(git.parent()?.join(place))
}

#[cfg(test)]
mod tests {
    use super::branch;

    #[test]
    fn reads_a_branch_a_commit_and_a_worktree() {
        let root = std::env::temp_dir().join(format!("ez-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            let _ = path.parent().map(std::fs::create_dir_all);
            assert!(std::fs::write(path, text).is_ok());
        };
        write("repo/.git/HEAD", "ref: refs/heads/feat/one\n");
        write("repo/src/deep/a.rs", "");
        write("tree/.git", "gitdir: ../repo/.git/worktrees/tree\n");
        write("repo/.git/worktrees/tree/HEAD", "0123456789abcdef\n");
        assert_eq!(branch(&root.join("repo/src/deep")).as_deref(), Some("feat/one"));
        assert_eq!(branch(&root.join("tree")).as_deref(), Some("0123456"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(branch(&root), None);
    }
}
