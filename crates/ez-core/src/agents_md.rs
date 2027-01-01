//! Finds the instructions a user and a project wrote for the model: `AGENTS.md`, or the file of another tool where
//! there is none.

use std::path::{Path, PathBuf};

use ez_protocol::repository::is_repository;

/// One discovered instruction file and its text content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsFile {
    /// Where the file is.
    pub path: PathBuf,
    /// Raw Markdown contents of the file.
    pub content: String,
}

/// The names an instruction file goes by. In one folder the first that is there counts.
pub(crate) const NAMES: [&str; 6] = [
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
    let home = ez_protocol::home::home();
    let own = ez_protocol::home::config_dir().map(|dir| dir.join("ezcode/AGENTS.md"));
    let others = home.iter().flat_map(|home| HOME_NAMES.map(|name| home.join(name)));
    own.into_iter().chain(others).collect()
}

/// Loads the user's instructions, the first of `user_files` that is there, and then the project's: one file
/// per folder, from the repository's top down to `cwd`.
pub fn load_agents_md(user_files: &[PathBuf], cwd: &Path) -> Vec<AgentsFile> {
    let home = ez_protocol::home::home();
    load_agents_md_in(user_files, cwd, home.as_deref())
}

fn load_agents_md_in(user_files: &[PathBuf], cwd: &Path, home: Option<&Path>) -> Vec<AgentsFile> {
    let mut files: Vec<AgentsFile> = user_files.iter().find_map(|path| load(path)).into_iter().collect();
    let mut folders = instruction_folders(cwd, home);
    folders.reverse();
    let project = folders
        .iter()
        .find(|dir| is_repository(dir) && home != Some(dir.as_path()))
        .map_or(cwd, PathBuf::as_path);
    let root = (Some(project) != home).then(|| project.canonicalize().ok()).flatten();
    for dir in &folders {
        let in_project = root.is_some() && dir.starts_with(project);
        let found = NAMES.iter().find_map(|name| {
            let candidate = dir.join(name);
            stays(&candidate, root.as_deref(), in_project)
                .then(|| load(&candidate))
                .flatten()
        });
        // The user's own file can lie on the way, when the project is below it, and links can share one file.
        files.extend(found.filter(|found| files.iter().all(|known| !same_file(&known.path, &found.path))));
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

/// Whether two paths lead to one file, through links or not.
fn same_file(one: &Path, other: &Path) -> bool {
    one == other
        || one
            .canonicalize()
            .is_ok_and(|real| other.canonicalize().is_ok_and(|also| real == also))
}

/// The folders to look in, nearest first: up to the repository's top or home, and only `cwd` outside both.
fn instruction_folders(cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let folders: Vec<PathBuf> = cwd.ancestors().map(Path::to_path_buf).collect();
    let top = folders
        .iter()
        .position(|dir| is_repository(dir) || home == Some(dir.as_path()));
    folders.into_iter().take(top.map_or(1, |at| at + 1)).collect()
}

/// False when a link can leave the project, or when an ancestor file is a link at all.
fn stays(file: &Path, root: Option<&Path>, in_project: bool) -> bool {
    let Ok(real) = file.canonicalize() else {
        return false;
    };
    if !real.is_file() {
        return false;
    }
    let is_link = std::fs::symlink_metadata(file).is_ok_and(|meta| meta.file_type().is_symlink());
    if in_project {
        return root.is_some_and(|root| real.starts_with(root)) && (!is_link || is_instructions(&real));
    }
    !is_link
}

/// True for Markdown and the names of instruction files. A link to anything else could name a file with keys.
fn is_instructions(real: &Path) -> bool {
    real.extension().is_some_and(|kind| kind == "md" || kind == "mdc")
        || NAMES.iter().any(|name| Path::new(name).file_name() == real.file_name())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_leads_out_of_the_project_gives_no_instructions() {
        let base = std::env::temp_dir().join(format!("ez-agents-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (project, private) = (base.join("project"), base.join("private"));
        assert!(std::fs::create_dir_all(project.join(".git/refs")).is_ok());
        assert!(std::fs::create_dir_all(&private).is_ok());
        assert!(std::fs::write(private.join("AGENTS.md"), "PRIVATE").is_ok());
        assert!(std::fs::write(project.join("AGENTS.md"), "rules").is_ok());
        let notes = project.join("notes");
        assert!(std::os::unix::fs::symlink(&private, &notes).is_ok());
        let read: Vec<String> = load_agents_md_in(&[], &notes, None)
            .into_iter()
            .map(|file| file.content)
            .collect();
        assert_eq!(read, ["rules"]);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_file_shared_through_links_is_read_once() {
        let base = std::env::temp_dir().join(format!("ez-agents-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (home, config) = (base.join("home"), base.join("config"));
        let project = home.join("project");
        let nested = project.join("nested");
        for folder in [&nested, &project.join(".git/refs"), &config, &home.join(".agents")] {
            assert!(std::fs::create_dir_all(folder).is_ok());
        }
        let link = |from: PathBuf, to: PathBuf| std::os::unix::fs::symlink(from, to).is_ok();
        assert!(std::fs::write(home.join(".agents/AGENTS.md"), "my rules").is_ok());
        assert!(link(home.join(".agents/AGENTS.md"), config.join("AGENTS.md")));
        assert!(std::fs::write(project.join("AGENTS.md"), "project rules").is_ok());
        assert!(link(project.join("AGENTS.md"), nested.join("AGENTS.md")));
        let loaded = load_agents_md_in(&[config.join("AGENTS.md")], &nested, Some(&home));
        let texts: Vec<&str> = loaded.iter().map(|file| file.content.as_str()).collect();
        assert_eq!(texts, ["my rules", "project rules"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_link_in_a_project_below_home_cannot_leave_the_project() {
        let base = std::env::temp_dir().join(format!("ez-agents-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let project = home.join("project");
        assert!(std::fs::create_dir_all(&project).is_ok());
        assert!(std::fs::write(home.join("secret.md"), "PRIVATE").is_ok());
        assert!(std::fs::write(home.join("AGENTS.md"), "home rules").is_ok());
        let link = project.join("AGENTS.md");
        assert!(std::os::unix::fs::symlink(home.join("secret.md"), &link).is_ok());
        let loaded = load_agents_md_in(&[], &project, Some(&home));
        let texts: Vec<&str> = loaded.iter().map(|file| file.content.as_str()).collect();
        assert_eq!(texts, ["home rules"], "a link out of the project is ignored");
        let _ = std::fs::remove_file(&link);
        assert!(std::fs::write(&link, "project rules").is_ok());
        let loaded = load_agents_md_in(&[], &project, Some(&home));
        let texts: Vec<&str> = loaded.iter().map(|file| file.content.as_str()).collect();
        assert_eq!(texts, ["home rules", "project rules"]);

        assert!(std::fs::write(project.join(".env"), "PRIVATE").is_ok());
        assert!(std::fs::write(project.join("rules.md"), "shared rules").is_ok());
        for (target, wanted) in [(".env", None), ("rules.md", Some("shared rules"))] {
            assert!(std::fs::remove_file(&link).is_ok());
            assert!(std::os::unix::fs::symlink(target, &link).is_ok());
            let loaded = load_agents_md_in(&[], &project, Some(&home));
            let last = loaded.iter().map(|file| file.content.as_str()).nth(1);
            assert_eq!(last, wanted, "a link inside the project to {target}");
        }

        assert!(std::fs::create_dir_all(home.join(".git/refs")).is_ok());
        assert!(std::fs::remove_file(&link).is_ok());
        assert!(std::os::unix::fs::symlink(home.join("secret.md"), &link).is_ok());
        let loaded = load_agents_md_in(&[], &project, Some(&home));
        assert!(
            loaded.iter().all(|file| !file.content.contains("PRIVATE")),
            "a home repository does not make a project link safe"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn a_folder_outside_home_and_git_reads_only_its_own_instructions() {
        let base = std::env::temp_dir().join(format!("ez-agents-planted-{}", std::process::id()));
        let project = base.join("project");
        assert!(std::fs::create_dir_all(&project).is_ok());
        assert!(std::fs::write(base.join("AGENTS.md"), "planted by someone else").is_ok());
        assert!(load_agents_md_in(&[], &project, None).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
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
