//! The project's files, for naming one in a message.

use std::path::Path;

use ignore::WalkBuilder;

/// Every file under `root` that git would not ignore, as paths from there, in order.
pub fn project_files(root: &Path) -> Vec<String> {
    let walk = WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    let mut files: Vec<String> = walk
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let text = entry.path().strip_prefix(root).ok()?.display().to_string();
            Some(if cfg!(windows) { text.replace('\\', "/") } else { text })
        })
        .collect();
    files.sort_unstable();
    files
}

#[cfg(test)]
mod tests {
    use super::project_files;

    #[test]
    fn lists_what_git_would_not_ignore() {
        let root = std::env::temp_dir().join(format!("ez-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in [
            (".git/HEAD", ""),
            (".gitignore", "target\n"),
            ("target/out", ""),
            ("src/b.rs", ""),
            ("src/a.rs", ""),
        ] {
            let path = root.join(path);
            let _ = path.parent().map(std::fs::create_dir_all);
            assert!(std::fs::write(path, text).is_ok());
        }
        assert_eq!(project_files(&root), [".gitignore", "src/a.rs", "src/b.rs"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
