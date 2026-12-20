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
    let mut ancestors = Vec::new();
    let mut cursor = Some(cwd);
    while let Some(dir) = cursor {
        ancestors.push(dir.to_path_buf());
        if dir.join(".git").exists() {
            break;
        }
        cursor = dir.parent();
    }
    ancestors.reverse();
    for dir in ancestors {
        let candidate = dir.join("AGENTS.md");
        if candidate.is_file()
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
