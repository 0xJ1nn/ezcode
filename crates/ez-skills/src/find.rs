//! Finds skills where `ez` and other tools keep them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::head;

/// The folders with skills below a project's folder, those of `ez` first.
const PROJECT: [&str; 5] = [
    ".ez/skills",
    ".agents/skills",
    ".claude/skills",
    ".opencode/skills",
    ".cursor/skills",
];
/// The folders with the user's skills for other tools, below their home.
const HOME: [&str; 4] = [
    ".agents/skills",
    ".claude/skills",
    ".config/opencode/skills",
    ".cursor/skills",
];
/// How deep below such a folder a skill may be.
const DEPTH: usize = 4;

/// One skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    /// What it is called, from the name of its folder when it does not say.
    pub name: String,
    /// What it is for and when to use it.
    pub description: String,
    /// The folder with its `SKILL.md` and everything else that belongs to it.
    pub folder: PathBuf,
    /// Only the user may open it; the model is not told about it.
    pub user_only: bool,
}

impl Skill {
    /// The text below the head of its `SKILL.md`, as it is now.
    pub fn body(&self) -> std::io::Result<String> {
        let text = std::fs::read_to_string(self.folder.join("SKILL.md"))?;
        Ok(head::split(&text)
            .map_or(text.as_str(), |(_, body)| body)
            .trim()
            .to_owned())
    }
}

/// Where skills for `cwd` can be, the one that counts first: from `cwd` up to the repository's top, then the
/// user's own.
pub fn skill_folders(cwd: &Path, home: Option<&Path>, config: Option<&Path>) -> Vec<PathBuf> {
    let top = cwd.ancestors().position(|dir| dir.join(".git").exists());
    let project = cwd.ancestors().take(top.map_or(1, |at| at + 1));
    let mut folders: Vec<PathBuf> = project
        // The home folder holds the user's skills, which come after the project's.
        .filter(|dir| Some(*dir) != home)
        .flat_map(|dir| PROJECT.iter().map(|name| dir.join(name)))
        .collect();
    folders.extend(config.map(|config| config.join("skills")));
    folders.extend(home.into_iter().flat_map(|home| HOME.map(|name| home.join(name))));
    folders
}

/// Every skill below `folders`, by name. When two have the same name, the one in the earlier folder counts.
pub fn find_skills(folders: &[PathBuf]) -> Vec<Skill> {
    let mut found: BTreeMap<String, Skill> = BTreeMap::new();
    for folder in folders {
        let mut here = Vec::new();
        look(folder, DEPTH, &mut here);
        for skill in here {
            found.entry(skill.name.clone()).or_insert(skill);
        }
    }
    found.into_values().collect()
}

fn look(folder: &Path, depth: usize, found: &mut Vec<Skill>) {
    if let Some(skill) = read(folder) {
        found.push(skill);
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut inner: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !is_skipped(path))
        .collect();
    inner.sort();
    if depth > 0 {
        for folder in inner {
            look(&folder, depth - 1, found);
        }
    }
}

fn is_skipped(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    name.starts_with('.') || name == "node_modules"
}

/// The skill in a folder. One without a description is left out: nobody could tell when to use it.
fn read(folder: &Path) -> Option<Skill> {
    let text = std::fs::read_to_string(folder.join("SKILL.md")).ok()?;
    let (head, _) = head::split(&text)?;
    let own = folder.file_name()?.to_str()?;
    let name = if head.name.is_empty() { own } else { &head.name };
    let fits = |ch: char| ch.is_alphanumeric() || matches!(ch, '-' | '_');
    if head.description.is_empty() || !name.chars().all(fits) {
        return None;
    }
    Some(Skill {
        name: name.to_owned(),
        description: head.description,
        folder: folder.canonicalize().ok()?,
        user_only: head.user_only,
    })
}
