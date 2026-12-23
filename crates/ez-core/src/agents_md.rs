//! Finds the instructions a user and a project wrote for the model: `AGENTS.md`, or the file of another tool where
//! there is none.

use std::path::{Path, PathBuf};

/// One discovered instruction file and its text content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsFile {
    /// Where the file is.
    pub path: PathBuf,
    /// Raw Markdown contents of the file.
    pub content: String,
}

/// The names an instruction file goes by. In one folder the first that is there counts.
const NAMES: [&str; 6] = [
    "AGENTS.md",
    "CLAUDE.md",
    ".claude/CLAUDE.md",
    "GEMINI.md",
    ".cursorrules",
    ".github/copilot-instructions.md",
];
/// The user's own instructions for other tools, below their home.
const HOME_NAMES: [&str; 4] = [
    ".claude/CLAUDE.md",
    ".codex/AGENTS.md",
    ".config/opencode/AGENTS.md",
    ".gemini/GEMINI.md",
];

/// Where the user's own instructions for every project can be, the first found first.
pub fn user_instructions() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let config = config.or_else(|| home.as_ref().map(|home| home.join(".config")));
    let own = config.map(|dir| dir.join("ezcode/AGENTS.md"));
    let others = home.iter().flat_map(|home| HOME_NAMES.map(|name| home.join(name)));
    own.into_iter().chain(others).collect()
}

/// Loads the user's instructions, the first of `user_files` that is there, and then the project's: one file
/// per folder, from the repository's top down to `cwd`.
pub fn load_agents_md(user_files: &[PathBuf], cwd: &Path) -> Vec<AgentsFile> {
    let mut files: Vec<AgentsFile> = user_files.iter().find_map(|path| load(path)).into_iter().collect();
    let mut folders = instruction_folders(cwd);
    folders.reverse();
    let top = folders.first().and_then(|dir| dir.canonicalize().ok());
    for dir in folders {
        let found = NAMES.iter().find_map(|name| {
            let candidate = dir.join(name);
            load(&candidate).filter(|_| stays(&candidate, top.as_deref()))
        });
        // The user's own file can lie on the way, when the project is below it.
        files.extend(found.filter(|found| files.iter().all(|known| known.path != found.path)));
    }
    files
}

fn load(path: &Path) -> Option<AgentsFile> {
    let content = std::fs::read_to_string(path).ok()?;
    (!content.trim().is_empty()).then(|| AgentsFile {
        path: path.to_path_buf(),
        content,
    })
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

/// Formats the loaded files into a single system prompt block.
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
