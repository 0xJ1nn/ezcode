//! `ez import`: turns the slash commands of other coding tools into skills. The files of those tools stay as they are.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use ez_core::{Config, holds_secrets, visible_text};
use ez_skills::{find_skills, skill_folders, split_head};
use ez_tui::commands::find_slash;
use ez_tui::kit::tilde;

use crate::output;

/// Where tools keep slash commands as Markdown files: below a project's folder, and below the user's home.
const PROJECT: [(&str, &str); 4] = [
    ("Claude Code", ".claude/commands"),
    ("opencode", ".opencode/commands"),
    ("opencode", ".opencode/command"),
    ("Cursor", ".cursor/commands"),
];
const HOME: [(&str, &str); 5] = [
    ("Claude Code", ".claude/commands"),
    ("Codex", ".codex/prompts"),
    ("opencode", ".config/opencode/commands"),
    ("opencode", ".config/opencode/command"),
    ("Cursor", ".cursor/commands"),
];
/// What `ez` has no place for yet, in either folder.
const NOT_YET: [(&str, &str); 7] = [
    ("MCP servers", ".mcp.json"),
    ("MCP servers", ".cursor/mcp.json"),
    ("rules", ".cursor/rules"),
    ("subagents", ".claude/agents"),
    ("subagents", ".opencode/agents"),
    ("subagents", ".config/opencode/agents"),
    ("Gemini CLI commands", ".gemini/commands"),
];
/// How deep below a folder of commands a file may be.
const DEPTH: usize = 4;

/// Where to look, and where the user's own skills are.
pub struct Places {
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
    /// The user's config folder for `ez`.
    pub config: Option<PathBuf>,
}

impl Places {
    /// The user's own folders, and `cwd`.
    pub fn of(cwd: PathBuf) -> Self {
        Self {
            cwd,
            home: std::env::var_os("HOME").map(PathBuf::from),
            config: Config::user_path().and_then(|path| path.parent().map(Path::to_path_buf)),
        }
    }
}

/// What to do with what was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    /// Only show it.
    DryRun,
    /// Ask first.
    Ask,
    /// The user already agreed.
    Given,
}

/// One command that can become a skill.
struct Item {
    name: String,
    tool: &'static str,
    from: PathBuf,
    folder: PathBuf,
    text: String,
}

#[derive(Default)]
struct Found {
    items: Vec<Item>,
    /// Commands whose name is taken, and by what.
    taken: Vec<(String, &'static str)>,
    not_yet: Vec<(&'static str, PathBuf)>,
}

/// Shows what other tools have, and imports it when `consent` allows.
pub fn import(places: &Places, consent: Consent) -> anyhow::Result<()> {
    let found = find(places);
    output::text(&visible_text(&report(&found, &places.cwd)))?;
    let count = match found.items.len() {
        0 => return Ok(()),
        1 => "1 command".to_owned(),
        more => format!("{more} commands"),
    };
    match consent {
        Consent::DryRun => return Ok(()),
        Consent::Ask if !std::io::stdin().is_terminal() => {
            bail!("nothing was imported; add --yes to import without a question")
        }
        Consent::Ask if !agrees(&count)? => {
            output::line("Nothing was imported.")?;
            return Ok(());
        }
        Consent::Ask | Consent::Given => {}
    }
    for item in &found.items {
        write(item).with_context(|| format!("cannot write {}", item.folder.display()))?;
    }
    output::line(&format!("{count} imported. In ez, type / to see them."))?;
    Ok(())
}

fn agrees(count: &str) -> std::io::Result<bool> {
    output::text(&format!("\nImport {count}? [y/N] "))?;
    output::flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Never replaces a file: `find` left out the names that are taken, and this refuses one that appeared since.
fn write(item: &Item) -> std::io::Result<()> {
    std::fs::create_dir_all(&item.folder)?;
    let mut file = std::fs::File::create_new(item.folder.join("SKILL.md"))?;
    file.write_all(item.text.as_bytes())
}

fn find(places: &Places) -> Found {
    let home = places.home.as_deref();
    let config = places.config.as_deref();
    let known = find_skills(&skill_folders(&places.cwd, home, config));
    let mut names: BTreeSet<String> = known.into_iter().map(|skill| skill.name).collect();
    let mut found = Found::default();
    for folder in project_folders(&places.cwd, home) {
        let root = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
        for (tool, commands) in PROJECT {
            found.add(
                tool,
                &folder.join(commands),
                &folder.join(".ez/skills"),
                &mut names,
                Where::Project(&root),
            );
        }
        found.look_for_the_rest(folder);
    }
    if let (Some(home), Some(config)) = (home, config) {
        for (tool, commands) in HOME {
            found.add(
                tool,
                &home.join(commands),
                &config.join("skills"),
                &mut names,
                Where::Home,
            );
        }
        found.look_for_the_rest(home);
    }
    found
}

/// Where a command file comes from, and what links there may lead to.
#[derive(Clone, Copy)]
enum Where<'a> {
    /// A project folder, whose files and destinations must stay below it.
    Project(&'a Path),
    /// The user's home folder, where links to dotfiles stay allowed.
    Home,
}

/// From `cwd` up to the repository's top, without the home folder.
fn project_folders<'a>(cwd: &'a Path, home: Option<&'a Path>) -> impl Iterator<Item = &'a Path> {
    let top = cwd.ancestors().position(|dir| dir.join(".git").exists());
    cwd.ancestors()
        .take(top.map_or(1, |at| at + 1))
        .filter(move |dir| Some(*dir) != home)
}

impl Found {
    fn add(
        &mut self,
        tool: &'static str,
        commands: &Path,
        skills: &Path,
        names: &mut BTreeSet<String>,
        place: Where<'_>,
    ) {
        let files = match place {
            Where::Project(root) if !commands.canonicalize().is_ok_and(|real| real.starts_with(root)) => Vec::new(),
            Where::Project(root) => project_markdown_files(commands, root, DEPTH),
            Where::Home => markdown_files(commands, DEPTH),
        };
        for from in files {
            let Ok(real) = from.canonicalize() else {
                continue;
            };
            // A link to anything but Markdown could name a file with keys.
            let is_markdown = real.extension().is_some_and(|kind| kind == "md");
            if !is_markdown || holds_secrets(&real.to_string_lossy()) {
                continue;
            }
            if let Where::Project(root) = place
                && !real.starts_with(root)
            {
                continue;
            }
            let name = name_of(from.strip_prefix(commands).unwrap_or(&from));
            let Some(text) = std::fs::read_to_string(&from)
                .ok()
                .and_then(|text| skill_text(&name, &text))
            else {
                continue;
            };
            let folder = skills.join(&name);
            if let Where::Project(root) = place
                && !destination_inside(root, &folder)
            {
                self.taken.push((name, "its destination is outside the project"));
                continue;
            }
            if find_slash(&format!("/{name}")).is_some() {
                self.taken.push((name, "ez has a command with this name"));
            } else if !names.insert(name.clone()) || folder.exists() {
                self.taken.push((name, "there is a skill with this name"));
            } else {
                self.items.push(Item {
                    name,
                    tool,
                    from,
                    folder,
                    text,
                });
            }
        }
    }

    fn look_for_the_rest(&mut self, folder: &Path) {
        let there = NOT_YET.map(|(what, path)| (what, folder.join(path)));
        self.not_yet.extend(there.into_iter().filter(|(_, path)| path.exists()));
    }
}

fn markdown_files(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() && depth > 0 {
            files.extend(markdown_files(&path, depth - 1));
        } else if path.is_file() && path.extension().is_some_and(|kind| kind == "md") {
            files.push(path);
        }
    }
    files
}

fn project_markdown_files(folder: &Path, root: &Path, depth: usize) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() && depth > 0 {
            if path.canonicalize().is_ok_and(|real| real.starts_with(root)) {
                files.extend(project_markdown_files(&path, root, depth - 1));
            }
        } else if path.is_file() && path.extension().is_some_and(|kind| kind == "md") {
            files.push(path);
        }
    }
    files
}

/// True when the nearest existing folder of `destination` is still below `root`.
fn destination_inside(root: &Path, destination: &Path) -> bool {
    let mut current = destination.to_path_buf();
    loop {
        if let Ok(real) = current.canonicalize() {
            return real.starts_with(root);
        }
        if std::fs::symlink_metadata(&current).is_ok() {
            return false;
        }
        let Some(parent) = current.parent() else {
            return false;
        };
        if parent == current {
            return false;
        }
        current = parent.to_path_buf();
    }
}

/// `front/new page.md` becomes `front-new-page`: the letters a skill's name can have.
fn name_of(path: &Path) -> String {
    let path = path.with_extension("");
    path.to_string_lossy()
        .chars()
        .map(|ch| if ch.is_alphanumeric() || ch == '_' { ch } else { '-' })
        .collect()
}

/// The `SKILL.md` of a command. `None` for a command without text.
fn skill_text(name: &str, command: &str) -> Option<String> {
    let (described, body) = match split_head(command) {
        Some((head, body)) => (head.description, body.trim()),
        None => (String::new(), command.trim()),
    };
    let first = body.lines().next()?.trim_start_matches('#').trim();
    let description = if described.is_empty() { first } else { &described };
    let description = if description.is_empty() { name } else { description };
    Some(format!(
        "---\nname: {name}\ndescription: '{}'\ndisable-model-invocation: true\n---\n\n{body}\n",
        description.replace('\'', "''")
    ))
}

/// The list, with paths as seen from `cwd`.
fn report(found: &Found, cwd: &Path) -> String {
    let short = |path: &Path| {
        let text = path.strip_prefix(cwd).unwrap_or(path).display().to_string();
        let text = if cfg!(windows) { text.replace('\\', "/") } else { text };
        tilde(&text)
    };
    let mut text = String::new();
    if found.items.is_empty() {
        text.push_str("There are no commands to import from Claude Code, Codex, opencode or Cursor.\n");
    } else {
        text.push_str("These commands can become skills in ez:\n");
    }
    for item in &found.items {
        let _ = writeln!(text, "  /{}  ({}, {})", item.name, item.tool, short(&item.from));
        let _ = writeln!(text, "      to {}", short(&item.folder));
    }
    if !found.taken.is_empty() {
        text.push_str("\nThese commands stay where they are:\n");
    }
    for (name, why) in &found.taken {
        let _ = writeln!(text, "  /{name}  {why}");
    }
    if !found.not_yet.is_empty() {
        text.push_str("\nez cannot import these yet:\n");
    }
    for (what, path) in &found.not_yet {
        let _ = writeln!(text, "  {what}  {}", short(path));
    }
    text.push_str("\nInstructions and skills of these tools need no import. ez reads them where they are.\n");
    text
}
