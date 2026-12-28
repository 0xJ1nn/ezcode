//! Where a git repository begins.

use std::path::Path;

/// Whether `folder` is the top of a git repository or worktree.
///
/// Like git, it passes over an empty `.git`. The sandbox on Linux puts one where a project has none, while a
/// command runs.
pub fn is_repository(folder: &Path) -> bool {
    let git = folder.join(".git");
    std::fs::read_dir(&git).map_or_else(|_| git.exists(), |mut inside| inside.next().is_some())
}

#[cfg(test)]
mod tests {
    use super::is_repository;

    #[test]
    fn an_empty_git_folder_is_no_repository() {
        let place = std::env::temp_dir().join(format!("ez-repository-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        let (repository, worktree, empty) = (place.join("repository"), place.join("worktree"), place.join("empty"));
        assert!(std::fs::create_dir_all(repository.join(".git/refs")).is_ok());
        assert!(std::fs::create_dir_all(&worktree).is_ok());
        assert!(std::fs::write(worktree.join(".git"), "gitdir: ../repository/.git/worktrees/one\n").is_ok());
        assert!(std::fs::create_dir_all(empty.join(".git")).is_ok());
        let found = [&repository, &worktree, &empty, &place].map(|folder| is_repository(folder));
        let _ = std::fs::remove_dir_all(&place);
        assert_eq!(found, [true, true, false, false]);
    }
}
