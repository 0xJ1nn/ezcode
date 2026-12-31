//! Crew member folders (`member.md`, `notes.md`, `mine.jsonc`) loaded from user config and project `.ez/crew/`.

use std::fs;
use std::path::{Path, PathBuf};

use ez_protocol::{Effort, PermissionRules};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned while loading or saving crew members.
#[derive(Debug, Error)]
pub enum CrewError {
    /// Filesystem read or write failed.
    #[error("crew file error at {path}: {message}")]
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying OS reason.
        message: String,
    },
    /// Invalid slug or member definition.
    #[error("invalid crew member: {0}")]
    Invalid(String),
}

/// Where a crew member lives on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberPlace {
    /// Personal crew member under `~/.config/ezcode/crew/<slug>/`.
    User,
    /// Project-scoped crew member under `<project>/.ez/crew/<slug>/`.
    Project,
}

/// One time or event trigger belonging to a crew member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberSchedule {
    /// Raw schedule expression (e.g. `weekday 09:00` or `on: pull request merged`).
    pub when: String,
    /// Task prompt executed when triggered.
    pub task: String,
    /// Whether this schedule is enabled (imported copies start disabled).
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Local user overrides stored in `mine.jsonc` beside `member.md` so updates never overwrite personal choices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberOverrides {
    /// Optional custom display name.
    pub name: Option<String>,
    /// Optional look reference (for example `jelly/ghost` or `mine/cat`).
    pub look: Option<String>,
    /// Optional model override (`provider/id`).
    pub model: Option<String>,
    /// Optional effort override.
    pub effort: Option<Effort>,
    /// Optional additional permission rules merged with the member.
    pub may: Option<PermissionRules>,
}

/// One user-created crew member loaded from its folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// Directory slug (lowercase alphanumeric and `-`).
    pub slug: String,
    /// Human display name.
    pub name: String,
    /// Optional role slug referencing `roles/<slug>.md`.
    pub role: Option<String>,
    /// Freeform tags without `#` (for example `release`, `quality`).
    pub tags: Vec<String>,
    /// One-line summary of what the member does.
    pub does: String,
    /// Preferred model (`provider/id`), if pinned.
    pub model: Option<String>,
    /// Preferred thinking effort.
    pub effort: Option<Effort>,
    /// Look reference from a pack (`pack/id`), separate from the member itself.
    pub look: Option<String>,
    /// Skills assigned to this member.
    pub skills: Vec<String>,
    /// MCP server tools assigned to this member.
    pub tools: Vec<String>,
    /// Member-specific permission rules.
    pub may: PermissionRules,
    /// Scheduled times and event triggers.
    pub schedules: Vec<MemberSchedule>,
    /// Character and working style instructions (markdown body below frontmatter).
    pub character: String,
    /// Persistent markdown notes from `notes.md`.
    pub notes: String,
    /// Where this member lives.
    pub place: MemberPlace,
    /// Folder on disk.
    pub folder: PathBuf,
}

impl Member {
    /// Creates a minimal new member with safe defaults; only `slug` and `name` are required.
    pub fn new(slug: impl Into<String>, name: impl Into<String>, place: MemberPlace, folder: PathBuf) -> Self {
        Self {
            slug: slug.into(),
            name: name.into(),
            role: None,
            tags: Vec::new(),
            does: String::new(),
            model: None,
            effort: None,
            look: None,
            skills: Vec::new(),
            tools: Vec::new(),
            may: PermissionRules::default(),
            schedules: Vec::new(),
            character: String::new(),
            notes: String::new(),
            place,
            folder,
        }
    }

    /// Exports a shareable copy of `member.md` without personal notes, keys, or active schedules.
    pub fn shareable_markdown(&self) -> String {
        let mut copy = self.clone();
        copy.notes.clear();
        for sched in &mut copy.schedules {
            sched.enabled = false;
        }
        format_member_md(&copy)
    }
}

/// Validates a folder slug: lowercase ASCII letters, digits, or `-`, starting with alphanumeric.
pub fn valid_slug(slug: &str) -> bool {
    let mut chars = slug.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        || first.is_ascii_digit() && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// Loads all crew members from `user_dir` and optional `project_dir`. Returns empty when none exist.
pub fn load_crew(user_dir: Option<&Path>, project_dir: Option<&Path>) -> Result<Vec<Member>, CrewError> {
    let mut out = Vec::new();
    if let Some(dir) = user_dir {
        load_from_dir(dir, MemberPlace::User, &mut out)?;
    }
    if let Some(dir) = project_dir {
        load_from_dir(dir, MemberPlace::Project, &mut out)?;
    }
    out.sort_by(|left, right| left.slug.cmp(&right.slug));
    Ok(out)
}

fn load_from_dir(root: &Path, place: MemberPlace, out: &mut Vec<Member>) -> Result<(), CrewError> {
    if !root.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|error| CrewError::Io {
        path: root.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries.flatten() {
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let Some(slug) = folder.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let md_path = folder.join("member.md");
        if !md_path.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&md_path).map_err(|error| CrewError::Io {
            path: md_path.clone(),
            message: error.to_string(),
        })?;
        let mut member = parse_member_md(slug, &raw, place, folder.clone())?;
        let notes_path = folder.join("notes.md");
        if notes_path.is_file() {
            member.notes = fs::read_to_string(&notes_path).unwrap_or_default();
        }
        apply_overrides(&folder, &mut member);
        out.push(member);
    }
    Ok(())
}

fn apply_overrides(folder: &Path, member: &mut Member) {
    let path = folder.join("mine.jsonc");
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let clean = ez_core::jsonc::strip_jsonc(&raw);
    let Ok(over) = serde_json::from_str::<MemberOverrides>(&clean) else {
        return;
    };
    if let Some(name) = over.name {
        member.name = name;
    }
    if over.look.is_some() {
        member.look = over.look;
    }
    if over.model.is_some() {
        member.model = over.model;
    }
    if over.effort.is_some() {
        member.effort = over.effort;
    }
    if let Some(may) = over.may {
        member.may.allow.extend(may.allow);
        member.may.deny.extend(may.deny);
    }
}

/// Saves a crew member's `member.md` and `notes.md` inside its folder.
pub fn save_member(member: &Member) -> Result<(), CrewError> {
    if !valid_slug(&member.slug) {
        return Err(CrewError::Invalid(format!("invalid slug `{}`", member.slug)));
    }
    if member.name.trim().is_empty() {
        return Err(CrewError::Invalid("member name cannot be empty".to_owned()));
    }
    fs::create_dir_all(&member.folder).map_err(|error| CrewError::Io {
        path: member.folder.clone(),
        message: error.to_string(),
    })?;
    let md_path = member.folder.join("member.md");
    fs::write(&md_path, format_member_md(member)).map_err(|error| CrewError::Io {
        path: md_path,
        message: error.to_string(),
    })?;
    if !member.notes.is_empty() {
        let notes_path = member.folder.join("notes.md");
        fs::write(&notes_path, &member.notes).map_err(|error| CrewError::Io {
            path: notes_path,
            message: error.to_string(),
        })?;
    }
    Ok(())
}

/// Parses a `member.md` file with `---` frontmatter and markdown character body.
pub fn parse_member_md(slug: &str, raw: &str, place: MemberPlace, folder: PathBuf) -> Result<Member, CrewError> {
    let mut member = Member::new(slug.to_owned(), slug.to_owned(), place, folder);
    let trimmed = raw.trim_start();
    let Some(rest) = trimmed.strip_prefix("---") else {
        member.character = raw.trim().to_owned();
        return Ok(member);
    };
    let rest = rest
        .strip_prefix('\n')
        .or_else(|| rest.strip_prefix("\r\n"))
        .unwrap_or(rest);
    let Some((front, body)) = rest.split_once("\n---") else {
        member.character = raw.trim().to_owned();
        return Ok(member);
    };
    for line in front.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let (key, val) = (key.trim(), val.trim());
        match key {
            "name" if !val.is_empty() => member.name = unquote(val),
            "role" if !val.is_empty() => member.role = Some(unquote(val)),
            "does" => member.does = unquote(val),
            "model" if !val.is_empty() => member.model = Some(unquote(val)),
            "look" if !val.is_empty() => member.look = Some(unquote(val)),
            "tags" => member.tags = parse_list(val),
            "skills" => member.skills = parse_list(val),
            "tools" => member.tools = parse_list(val),
            "effort" => member.effort = parse_effort(val),
            "allow" => member.may.allow = parse_list(val),
            "deny" => member.may.deny = parse_list(val),
            _ => {}
        }
    }
    member.character = body.trim_start_matches(['\r', '\n']).trim().to_owned();
    Ok(member)
}

/// Formats a [`Member`] back into `member.md` frontmatter plus character body.
pub fn format_member_md(member: &Member) -> String {
    let mut lines = vec!["---".to_owned(), format!("name: {}", member.name)];
    for (k, v) in [("role", &member.role), ("model", &member.model), ("look", &member.look)] {
        if let Some(v) = v {
            lines.push(format!("{k}: {v}"));
        }
    }
    if !member.does.is_empty() {
        lines.push(format!("does: {}", member.does));
    }
    if let Some(effort) = member.effort {
        lines.push(format!("effort: {}", effort.name()));
    }
    for (k, list) in [
        ("tags", &member.tags),
        ("skills", &member.skills),
        ("tools", &member.tools),
        ("allow", &member.may.allow),
        ("deny", &member.may.deny),
    ] {
        if !list.is_empty() {
            lines.push(format!("{k}: [{}]", list.join(", ")));
        }
    }
    lines.push("---".to_owned());
    if !member.character.is_empty() {
        lines.push(member.character.clone());
    }
    lines.join("\n") + "\n"
}

fn unquote(val: &str) -> String {
    val.trim_matches('"').trim_matches('\'').to_owned()
}

fn parse_list(val: &str) -> Vec<String> {
    let inner = val.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(str::trim)
        .map(unquote)
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_effort(val: &str) -> Option<Effort> {
    match val.to_ascii_lowercase().as_str() {
        "off" => Some(Effort::Off),
        "low" => Some(Effort::Low),
        "medium" => Some(Effort::Medium),
        "high" => Some(Effort::High),
        "max" => Some(Effort::Max),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Member, MemberPlace, load_crew, parse_member_md, save_member};

    #[test]
    fn empty_directory_returns_no_members() -> Result<(), super::CrewError> {
        let dir = std::env::temp_dir().join(format!("ez-crew-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        assert!(load_crew(Some(&dir), None)?.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn round_trips_member_folder_and_mine_overrides() -> Result<(), super::CrewError> {
        let dir = std::env::temp_dir().join(format!("ez-crew-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("release");
        let mut m = Member::new("release", "Iris", MemberPlace::User, folder.clone());
        m.role = Some("release-lead".to_owned());
        m.tags = vec!["release".to_owned()];
        m.does = "Gets versions out of the door".to_owned();
        m.character = "Quick and exact.".to_owned();
        m.notes = "Versions ship on Thursdays.".to_owned();
        save_member(&m)?;
        std::fs::write(
            folder.join("mine.jsonc"),
            "// override look\n{ \"look\": \"jelly/ghost\" }",
        )
        .ok();
        let loaded = load_crew(Some(&dir), None)?;
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Iris");
        assert_eq!(loaded[0].look.as_deref(), Some("jelly/ghost"));
        assert_eq!(loaded[0].notes, "Versions ship on Thursdays.");
        let parsed = parse_member_md("release", &m.shareable_markdown(), MemberPlace::User, folder)?;
        assert!(parsed.notes.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
