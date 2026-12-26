//! Paths as permission rules see them: forward slashes, resolved aliases and the project root.

use std::path::{Component, Path, PathBuf};

use ez_sandbox::RUNS_LATER;

/// A file name as Windows resolves it: without an alternate data stream or trailing dots and spaces.
pub(super) fn file_name(name: &str) -> &str {
    if cfg!(windows) {
        let name = name.split(':').next().unwrap_or(name);
        name.trim_end_matches(['.', ' '])
    } else {
        name
    }
}

/// The path with its last component as Windows resolves it.
pub(super) fn plain_last_name(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((folders, name)) => format!("{folders}/{}", file_name(name)),
        None => file_name(path).to_owned(),
    }
}

/// A path with forward slashes, so rules written either way compare the same.
pub(super) fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

/// True when any part of the path is one of those files or folders.
pub(super) fn runs_later(path: &str) -> bool {
    slashes(path).split('/').any(|part| {
        let part = part.to_ascii_lowercase();
        let part = file_name(&part);
        part == ".git" || RUNS_LATER.contains(&part)
    })
}

/// The path from the project's root, without `.` and `..`, so a rule cannot be dodged by spelling.
pub(super) fn project_path(cwd: &Path, path: &str) -> String {
    let mut clean = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(clean.components().next_back(), Some(Component::Normal(_))) => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    let relative = strip_prefix_ci(&clean, cwd).unwrap_or(clean);
    slashes(&relative.display().to_string())
}

/// Removes `base` from the front of `path`, ignoring case on Windows.
fn strip_prefix_ci(path: &Path, base: &Path) -> Option<PathBuf> {
    let path_parts: Vec<Component<'_>> = path.components().collect();
    let base_parts: Vec<Component<'_>> = base.components().collect();
    if base_parts.is_empty() || base_parts.len() > path_parts.len() {
        return None;
    }
    let same = path_parts
        .iter()
        .zip(&base_parts)
        .all(|(left, right)| same_component(left, right));
    if !same {
        return None;
    }
    let mut rest = PathBuf::new();
    for part in &path_parts[base_parts.len()..] {
        rest.push(part.as_os_str());
    }
    Some(rest)
}

fn same_component(left: &Component<'_>, right: &Component<'_>) -> bool {
    if cfg!(windows) {
        left.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
    } else {
        left == right
    }
}
