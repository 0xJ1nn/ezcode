//! Permission checks for tool calls in Ask and Build modes with untrusted safeguards.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::command_parts::command_parts;
use crate::command_spellings::spellings;
use crate::config::{PermissionMode, PermissionRules};
use crate::question::Question;

/// Outcome of evaluating a pending tool call against active policy rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Proceed without asking the user.
    Allow,
    /// Refuse immediately without running the tool.
    Deny {
        /// Plain explanation shown to the user and model.
        reason: String,
    },
    /// Prompt the user before running the tool.
    Ask(Question),
}

/// Metadata describing a tool invocation needing permission evaluation.
#[derive(Debug, Clone, Copy)]
pub struct CallCheck<'a> {
    /// Tool name (`read`, `edit`, `write`, `shell`, `search`, `git`, `web`).
    pub name: &'a str,
    /// JSON input arguments.
    pub input: &'a Value,
    /// The project directory, so one file is one path however it is written.
    pub cwd: &'a Path,
    /// True when the action originated from untrusted content (files, web pages, tool output).
    pub untrusted: bool,
}

/// Evaluates whether a tool call should proceed, ask, or be refused.
pub fn check_permission(rules: &PermissionRules, call: CallCheck<'_>) -> Decision {
    let target = extract_target(call);
    if is_denied(rules, call.name, &target) {
        return Decision::Deny {
            reason: format!("blocked by deny rule for `{} {target}`", call.name),
        };
    }
    if rules.mode == PermissionMode::Auto {
        return Decision::Allow;
    }
    let ask = |target: String| Decision::Ask(Question::new(call.name, target, call.input, call.untrusted));
    if call.untrusted {
        return ask(target);
    }
    if is_allowed(rules, call.name, &target) {
        return Decision::Allow;
    }
    match call.name {
        "read" | "search" | "todo" => Decision::Allow,
        "git" if matches!(target.as_str(), "status" | "diff" | "log" | "show" | "branch") => Decision::Allow,
        "edit" | "write" if rules.mode == PermissionMode::Build => Decision::Allow,
        _ => ask(target),
    }
}

/// A command is refused when any command inside it is, however it is written.
fn is_denied(rules: &PermissionRules, name: &str, target: &str) -> bool {
    if matches_any(&rules.deny, name, target) {
        return true;
    }
    name == "shell"
        && spellings(target)
            .iter()
            .any(|command| matches_any(&rules.deny, name, command))
}

/// A command is allowed when it is written out in a rule, or when every command inside it is allowed.
fn is_allowed(rules: &PermissionRules, name: &str, target: &str) -> bool {
    if name != "shell" || rules.allow.iter().any(|rule| rule == target || rule == "*") {
        return matches_any(&rules.allow, name, target);
    }
    let command = command_parts(target);
    !command.hides_more
        && !command.parts.is_empty()
        && command.parts.iter().all(|part| matches_any(&rules.allow, name, part))
}

fn matches_any(patterns: &[String], name: &str, target: &str) -> bool {
    let key = format!("{name} {target}");
    patterns
        .iter()
        .any(|pattern| wildcard_match(pattern, target) || wildcard_match(pattern, &key))
}

fn extract_target(call: CallCheck<'_>) -> String {
    let text = |key: &str| call.input.get(key).and_then(Value::as_str);
    match call.name {
        "shell" => text("command").unwrap_or_default().trim().to_owned(),
        "web" => text("url").or_else(|| text("query")).unwrap_or_default().to_owned(),
        "git" => text("action").unwrap_or_default().to_owned(),
        _ => text("path")
            .map(|path| project_path(call.cwd, path))
            .unwrap_or_default(),
    }
}

/// The path from the project's root, without `.` and `..`, so a rule cannot be dodged by spelling.
fn project_path(cwd: &Path, path: &str) -> String {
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
    clean.strip_prefix(cwd).unwrap_or(&clean).display().to_string()
}

/// Simple `*` glob matcher supporting prefix, suffix, and contains patterns.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    if let Some(first) = parts.first()
        && !first.is_empty()
    {
        let Some(after) = rest.strip_prefix(first) else {
            return false;
        };
        rest = after;
    }
    let last_idx = parts.len() - 1;
    for part in &parts[1..last_idx] {
        if part.is_empty() {
            continue;
        }
        let Some(pos) = rest.find(part) else {
            return false;
        };
        rest = &rest[pos + part.len()..];
    }
    if let Some(last) = parts.last()
        && !last.is_empty()
    {
        return rest.ends_with(last);
    }
    true
}
