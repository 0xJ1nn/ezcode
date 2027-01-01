//! Finds commands: Markdown files that the user starts with `/name`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::find::{Skill, find_skills, project_folders, skill_folders};
use crate::head;

/// The folder with commands in a project's folder.
const PROJECT: &str = ".ez/commands";
/// The same beside the user's config.
const USER: &str = "commands";
/// How deep below such a folder a command may be.
const DEPTH: usize = 4;

/// Every skill and command a session in `cwd` can open, by name. When a skill and a command have the same name, the
/// skill counts.
pub fn find_all(cwd: &Path, home: Option<&Path>, config: Option<&Path>) -> Vec<Skill> {
    let mut found: BTreeMap<String, Skill> = find_skills(&skill_folders(cwd, home, config))
        .into_iter()
        .map(|skill| (skill.name.clone(), skill))
        .collect();
    let project = project_folders(cwd, home).map(|folder| (folder.join(PROJECT), Some(folder)));
    let user = config.map(|config| (config.join(USER), None));
    for (folder, project) in project.chain(user) {
        for file in command_files(&folder, project) {
            if let Some(command) = read(&folder, &file) {
                found.entry(command.name.clone()).or_insert(command);
            }
        }
    }
    found.into_values().collect()
}

/// The Markdown files below `folder`, in order. In a `project`, only those that really are inside it, because a link
/// in someone else's repository could lead to any file of the user.
pub fn command_files(folder: &Path, project: Option<&Path>) -> Vec<PathBuf> {
    let root = project.map(|project| project.canonicalize().unwrap_or_else(|_| project.to_path_buf()));
    let mut files = Vec::new();
    look(folder, root.as_deref(), DEPTH, &mut files);
    files
}

fn look(folder: &Path, root: Option<&Path>, depth: usize, files: &mut Vec<PathBuf>) {
    let is_inside = |path: &Path| match (root, path.canonicalize()) {
        (Some(root), Ok(real)) => real.starts_with(root),
        (None, Ok(_)) => true,
        (_, Err(_)) => false,
    };
    if !is_inside(folder) {
        return;
    }
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() && depth > 0 {
            look(&path, root, depth - 1, files);
        } else if is_markdown(&path) && is_inside(&path) {
            files.push(path);
        }
    }
}

/// A link to anything but Markdown could name a file with keys.
fn is_markdown(path: &Path) -> bool {
    let real = path.canonicalize().unwrap_or_default();
    path.is_file()
        && [path, &real]
            .iter()
            .all(|path| path.extension().is_some_and(|kind| kind == "md"))
}

/// The name of the command in a file, by its path below the folder with commands: `front/new page.md` is
/// `front-new-page`.
pub fn command_name(path: &Path) -> String {
    let path = path.with_extension("");
    path.to_string_lossy()
        .chars()
        .map(|ch| if ch.is_alphanumeric() || ch == '_' { ch } else { '-' })
        .collect()
}

/// What a command says it is for, or its first line, and its text. `None` for a command without text.
pub fn split_command(text: &str) -> Option<(String, &str)> {
    let (described, body) = match head::split(text) {
        Some((head, body)) => (head.description, body.trim()),
        None => (String::new(), text.trim()),
    };
    let first = body.lines().next()?.trim_start_matches('#').trim();
    let description = if described.is_empty() {
        first.to_owned()
    } else {
        described
    };
    Some((description, body))
}

fn read(folder: &Path, file: &Path) -> Option<Skill> {
    let text = std::fs::read_to_string(file).ok()?;
    let (description, _) = split_command(&text)?;
    Some(Skill {
        name: command_name(file.strip_prefix(folder).ok()?),
        description,
        folder: folder.canonicalize().ok()?,
        command: Some(file.to_path_buf()),
        user_only: true,
    })
}
