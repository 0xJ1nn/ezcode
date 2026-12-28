//! Which files of a project a fenced command must not open on Linux. A mount needs a file that is there, so each
//! one is found before the command starts.

use std::path::{Path, PathBuf};

use crate::Fence;

/// What a walk through the project found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// Files and folders nobody inside the sandbox may open.
    pub(crate) closed: Vec<PathBuf>,
    /// Folders that keep their name, since another one would take what is in them out of a rule.
    pub(crate) held: Vec<PathBuf>,
    /// Every `.git`, the project's own and those below it.
    pub(crate) repositories: Vec<PathBuf>,
}

/// Walks through the project, without following links and without entering the folders in `skip`.
pub(crate) fn search(root: &Path, fence: &Fence, skip: &[PathBuf]) -> Found {
    let mut found = Found::default();
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        // A folder that cannot be listed here cannot be listed by the command either.
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let Ok(below) = path.strip_prefix(root) else {
                continue;
            };
            let name = below.to_string_lossy();
            if denied(fence, &name) || (!kind.is_dir() && secret(fence, &name)) {
                found.closed.push(path);
                continue;
            }
            if entry.file_name() == ".git" {
                found.repositories.push(path.clone());
            }
            if !kind.is_dir() || skip.contains(&path) {
                continue;
            }
            if held(fence, &name) {
                found.held.push(path.clone());
            }
            // Git's own store: many files, all named after their content.
            if !name.ends_with(".git/objects") {
                open.push(path);
            }
        }
    }
    found
}

fn denied(fence: &Fence, name: &str) -> bool {
    fence.denied.iter().any(|rule| fits(rule, name))
}

fn secret(fence: &Fence, name: &str) -> bool {
    let listed = |names: &[String]| names.iter().any(|pattern| is_named(pattern, name));
    listed(&fence.secrets) && !listed(&fence.copies) && !fence.allowed.iter().any(|rule| fits(rule, name))
}

/// Whether a folder is part of the way to what a deny rule names. A rule that starts with `*/` holds in every
/// folder, whatever its name.
fn held(fence: &Fence, name: &str) -> bool {
    fence.denied.iter().any(|rule| {
        let mut ends = rule.match_indices('/').map(|(at, _)| &rule[..at]);
        ends.any(|folder| folder != "*" && fits(folder, name))
    })
}

/// Whether the end of a path has this name, in either letter case.
fn is_named(pattern: &str, path: &str) -> bool {
    let parts = pattern.matches('/').count() + 1;
    let start = path.rmatch_indices('/').nth(parts - 1).map_or(0, |(at, _)| at + 1);
    fits(&pattern.to_ascii_lowercase(), &path[start..].to_ascii_lowercase())
}

/// Whether the whole text fits a pattern, in which `*` stands for any letters, `/` among them.
fn fits(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(rest) = parts.next().and_then(|first| text.strip_prefix(first)) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return rest.is_empty();
    };
    let Some(mut rest) = rest.strip_suffix(last) else {
        return false;
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{fits, is_named};

    #[test]
    fn a_star_stands_for_any_letters() {
        for (pattern, text) in [
            ("keys/*", "keys/a/b.txt"),
            ("*/.env", "api/.env"),
            ("a/*/closed.txt", "a/b/closed.txt"),
            (".env", ".env"),
            ("*.pem", "x/y.pem"),
            ("a*a", "aa"),
        ] {
            assert!(fits(pattern, text), "{pattern} {text}");
        }
        for (pattern, text) in [
            ("keys/*", "key/a"),
            ("*/.env", ".env"),
            (".env", ".env.local"),
            ("a*a", "a"),
            ("a*b*c", "acb"),
        ] {
            assert!(!fits(pattern, text), "{pattern} {text}");
        }
    }

    #[test]
    fn a_name_counts_in_every_folder_and_letter_case() {
        assert!(is_named(".env.*", "deep/down/.ENV.local"));
        assert!(is_named(".aws/credentials", "x/.aws/credentials"));
        assert!(!is_named(".env.*", ".env.d/readme"));
        assert!(!is_named(".env", "my.env"));
    }
}
