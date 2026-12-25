//! Turns a path into the one key a file has in a checkpoint store.

use std::path::{Component, Path, PathBuf};

/// How many links in a row are followed, as many as Linux follows itself.
const LINKS: usize = 40;

/// The file a tool writes when it writes to `path`: a link stands for its target, also while there is none.
pub(crate) fn normal_key(path: &Path) -> PathBuf {
    let mut key = own_key(path);
    for _ in 0..LINKS {
        let Ok(target) = std::fs::read_link(&key) else {
            break;
        };
        key = own_key(&key.parent().unwrap_or(Path::new("")).join(target));
    }
    key
}

/// The key of what stands at `path` itself, link or not. Only its folders are resolved.
pub(crate) fn own_key(path: &Path) -> PathBuf {
    let Some(name) = path.file_name() else {
        return path.to_path_buf();
    };
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut out = PathBuf::new();
    for part in folder.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            Component::ParentDir if !out.has_root() => out.push(part),
            Component::ParentDir => {}
            Component::RootDir | Component::Prefix(_) => out.push(part),
            Component::Normal(part) => {
                let next = out.join(part);
                out = if next.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink()) {
                    next.canonicalize().unwrap_or(next)
                } else {
                    next
                };
            }
        }
    }
    out.join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_dot_dot_is_normal() {
        assert_eq!(normal_key(Path::new("/a/b/../c.txt")), PathBuf::from("/a/c.txt"));
    }
}
