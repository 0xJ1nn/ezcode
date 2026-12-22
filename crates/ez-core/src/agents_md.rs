//! Discovers and concatenates global and project `AGENTS.md` instruction files.

use std::path::{Path, PathBuf};

/// One discovered instruction file and its text content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsFile {
    /// Absolute path to the loaded `AGENTS.md`.
    pub path: PathBuf,
    /// Raw Markdown contents of the file.
    pub content: String,
}

/// Loads `~/.config/ezcode/AGENTS.md` (when present) and every `AGENTS.md` from repo root to `cwd`.
pub fn load_agents_md(user_file: Option<&Path>, cwd: &Path) -> Vec<AgentsFile> {
    let mut files = Vec::new();
    if let Some(path) = user_file
        && let Ok(content) = std::fs::read_to_string(path)
        && !content.trim().is_empty()
    {
        files.push(AgentsFile {
            path: path.to_path_buf(),
            content,
        });
    }
    let mut folders = instruction_folders(cwd);
    folders.reverse();
    let top = folders.first().and_then(|dir| dir.canonicalize().ok());
    for dir in folders {
        let candidate = dir.join("AGENTS.md");
        if stays(&candidate, top.as_deref())
            && let Ok(content) = std::fs::read_to_string(&candidate)
            && !content.trim().is_empty()
        {
            files.push(AgentsFile {
                path: candidate,
                content,
            });
        }
    }
    files
}

/// The folders to look in, nearest first: up to the repository's top or home, and only `cwd` outside both.
fn instruction_folders(cwd: &Path) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let folders: Vec<PathBuf> = cwd.ancestors().map(Path::to_path_buf).collect();
    let top = folders
        .iter()
        .position(|dir| dir.join(".git").exists() || home.as_ref() == Some(dir));
    folders.into_iter().take(top.map_or(1, |at| at + 1)).collect()
}

/// False for a link that leaves the project for anything but Markdown: a clone could name a private file.
fn stays(file: &Path, top: Option<&Path>) -> bool {
    let Ok(real) = file.canonicalize() else {
        return false;
    };
    real.is_file()
        && (top.is_some_and(|top| real.starts_with(top)) || real.extension().is_some_and(|kind| kind == "md"))
}

/// Formats loaded `AGENTS.md` files into a single system prompt block.
pub fn combine_agents_md(files: &[AgentsFile]) -> String {
    let mut parts = Vec::new();
    for file in files {
        parts.push(format!(
            "## Instructions from {}\n\n{}",
            file.path.display(),
            file.content.trim()
        ));
    }
    parts.join("\n\n")
}
