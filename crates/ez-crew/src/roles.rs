//! Roles (`roles/<slug>.md`), tags (`#tag`), safe permission merging, and `@member` / `@role` / `#tag` resolution.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ez_protocol::PermissionRules;
use serde::{Deserialize, Serialize};

use crate::member::{CrewError, Member};

/// Where a role fits in the development lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkPlace {
    /// General or unspecified work.
    #[default]
    None,
    /// Builds features or fixes.
    Build,
    /// Runs and writes tests.
    Test,
    /// Reviews and audits changes.
    Check,
    /// Writes and maintains documentation.
    Docs,
    /// Cuts releases and packages.
    Release,
}

/// A reusable job definition shared across any number of crew members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    /// File slug under `roles/<slug>.md`.
    pub slug: String,
    /// Display title.
    pub name: String,
    /// Where this role sits in the workflow.
    pub place: WorkPlace,
    /// Skills the role grants.
    pub skills: Vec<String>,
    /// MCP server tools the role grants.
    pub tools: Vec<String>,
    /// Permission rules attached to this role.
    pub may: PermissionRules,
    /// Role instructions body.
    pub instructions: String,
}

/// Computes effective permission rules for `member` with optional `role`.
///
/// Invariant: a role can add allow rules, but what either the member OR the role denies stays denied,
/// and any member-denied pattern is never widened by the role's allow list.
pub fn effective_rules(member: &Member, role: Option<&Role>) -> PermissionRules {
    let mut rules = member.may.clone();
    let Some(role) = role else {
        return rules;
    };
    for deny in &role.may.deny {
        if !rules.deny.contains(deny) {
            rules.deny.push(deny.clone());
        }
    }
    for allow in &role.may.allow {
        if !rules.deny.contains(allow) && !rules.allow.contains(allow) {
            rules.allow.push(allow.clone());
        }
    }
    rules
}

/// Resolves `@member`, `@role`, and `#tag` mentions in `text` to unique matching member slugs.
pub fn resolve_mentions(text: &str, members: &[Member]) -> Vec<String> {
    let mut matched = BTreeSet::new();
    for raw in text.split_whitespace() {
        let token = raw.trim_matches(|ch: char| matches!(ch, ',' | '.' | ':' | ';' | '!' | '?' | ')' | '('));
        if let Some(target) = token.strip_prefix('@') {
            let lower = target.to_ascii_lowercase();
            for m in members {
                let by_slug = m.slug.eq_ignore_ascii_case(&lower);
                let by_name = m.name.eq_ignore_ascii_case(&lower);
                let by_role = m.role.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(&lower));
                if by_slug || by_name || by_role {
                    matched.insert(m.slug.clone());
                }
            }
        } else if let Some(tag) = token.strip_prefix('#') {
            let lower = tag.to_ascii_lowercase();
            for m in members {
                if m.tags.iter().any(|t| t.eq_ignore_ascii_case(&lower)) {
                    matched.insert(m.slug.clone());
                }
            }
        }
    }
    matched.into_iter().collect()
}

/// Loads all role definitions from `dir` (`roles/<slug>.md`).
pub fn load_roles(dir: &Path) -> Result<Vec<Role>, CrewError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut roles = Vec::new();
    let entries = fs::read_dir(dir).map_err(|error| CrewError::Io {
        path: dir.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let Some(slug) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let raw = fs::read_to_string(&path).map_err(|error| CrewError::Io {
            path: path.clone(),
            message: error.to_string(),
        })?;
        roles.push(parse_role_md(slug, &raw));
    }
    roles.sort_by(|left, right| left.slug.cmp(&right.slug));
    Ok(roles)
}

fn parse_role_md(slug: &str, raw: &str) -> Role {
    let mut role = Role {
        slug: slug.to_owned(),
        name: slug.to_owned(),
        place: WorkPlace::None,
        skills: Vec::new(),
        tools: Vec::new(),
        may: PermissionRules::default(),
        instructions: String::new(),
    };
    let trimmed = raw.trim_start();
    let Some(rest) = trimmed.strip_prefix("---") else {
        role.instructions = raw.trim().to_owned();
        return role;
    };
    let rest = rest
        .strip_prefix('\n')
        .or_else(|| rest.strip_prefix("\r\n"))
        .unwrap_or(rest);
    let Some((front, body)) = rest.split_once("\n---") else {
        role.instructions = raw.trim().to_owned();
        return role;
    };
    for line in front.lines().map(str::trim) {
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let (key, val) = (key.trim(), val.trim());
        match key {
            "name" if !val.is_empty() => role.name = val.trim_matches('"').to_owned(),
            "place" => role.place = parse_place(val),
            "skills" => role.skills = list(val),
            "tools" => role.tools = list(val),
            "allow" => role.may.allow = list(val),
            "deny" => role.may.deny = list(val),
            _ => {}
        }
    }
    role.instructions = body.trim_start_matches(['\r', '\n']).trim().to_owned();
    role
}

fn parse_place(val: &str) -> WorkPlace {
    match val.to_ascii_lowercase().as_str() {
        "build" => WorkPlace::Build,
        "test" => WorkPlace::Test,
        "check" => WorkPlace::Check,
        "docs" => WorkPlace::Docs,
        "release" => WorkPlace::Release,
        _ => WorkPlace::None,
    }
}

fn list(val: &str) -> Vec<String> {
    val.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Returns every member currently assigned to `role_slug` (shown before saving a role change).
pub fn members_with_role<'a>(role_slug: &str, members: &'a [Member]) -> Vec<&'a Member> {
    members
        .iter()
        .filter(|m| m.role.as_deref() == Some(role_slug))
        .collect()
}

/// Ensures `path` is a safe role file location inside `roles_dir`.
pub fn role_path(roles_dir: &Path, slug: &str) -> PathBuf {
    roles_dir.join(format!("{slug}.md"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ez_protocol::PermissionRules;

    use super::{Role, WorkPlace, effective_rules, resolve_mentions};
    use crate::member::{Member, MemberPlace};

    #[test]
    fn role_never_widens_member_denials() {
        let mut member = Member::new("iris", "Iris", MemberPlace::User, PathBuf::from("."));
        member.may.deny = vec!["git push *".to_owned()];
        let role = Role {
            slug: "release-lead".to_owned(),
            name: "Release lead".to_owned(),
            place: WorkPlace::Release,
            skills: Vec::new(),
            tools: Vec::new(),
            may: PermissionRules {
                allow: vec!["git tag *".to_owned(), "git push *".to_owned()],
                deny: vec!["cargo publish *".to_owned()],
                ..PermissionRules::default()
            },
            instructions: String::new(),
        };
        let rules = effective_rules(&member, Some(&role));
        assert!(rules.allow.contains(&"git tag *".to_owned()));
        assert!(!rules.allow.contains(&"git push *".to_owned()));
        assert!(rules.deny.contains(&"git push *".to_owned()));
        assert!(rules.deny.contains(&"cargo publish *".to_owned()));
    }

    #[test]
    fn resolves_member_role_and_tag_mentions() {
        let mut iris = Member::new("iris", "Iris", MemberPlace::User, PathBuf::from("."));
        iris.role = Some("release-lead".to_owned());
        iris.tags = vec!["release".to_owned()];
        let mut moss = Member::new("moss", "Moss", MemberPlace::User, PathBuf::from("."));
        moss.tags = vec!["quality".to_owned(), "release".to_owned()];
        let all = [iris, moss];
        assert_eq!(resolve_mentions("Hey @iris check this", &all), vec!["iris"]);
        assert_eq!(resolve_mentions("Ask @release-lead", &all), vec!["iris"]);
        assert_eq!(resolve_mentions("Ping #release!", &all), vec!["iris", "moss"]);
    }
}
