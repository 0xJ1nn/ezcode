//! Permission checks for tool calls in Ask and Build modes with untrusted safeguards.

use serde_json::Value;

use crate::config::{PermissionMode, PermissionRules};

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
    Ask {
        /// Short summary of what will happen.
        summary: String,
        /// When true, the UI must not offer "always allow".
        untrusted: bool,
    },
}

/// Metadata describing a tool invocation needing permission evaluation.
#[derive(Debug, Clone, Copy)]
pub struct CallCheck<'a> {
    /// Tool name (`read`, `edit`, `write`, `shell`, `search`, `git`, `web`).
    pub name: &'a str,
    /// JSON input arguments.
    pub input: &'a Value,
    /// True when the action originated from untrusted content (files, web pages, tool output).
    pub untrusted: bool,
}

/// Evaluates whether a tool call should proceed, ask, or be refused.
pub fn check_permission(rules: &PermissionRules, call: CallCheck<'_>) -> Decision {
    let target = extract_target(call.name, call.input);
    let rule_key = format!("{} {target}", call.name);
    if rules
        .deny
        .iter()
        .any(|pat| wildcard_match(pat, &target) || wildcard_match(pat, &rule_key))
    {
        return Decision::Deny {
            reason: format!("blocked by deny rule for `{rule_key}`"),
        };
    }
    if call.untrusted {
        return Decision::Ask {
            summary: format!("untrusted suggestion: {rule_key}"),
            untrusted: true,
        };
    }
    if rules
        .allow
        .iter()
        .any(|pat| wildcard_match(pat, &target) || wildcard_match(pat, &rule_key))
    {
        return Decision::Allow;
    }
    match call.name {
        "read" | "search" => Decision::Allow,
        "git" => match call.input.get("action").and_then(Value::as_str) {
            Some("status" | "diff" | "log" | "show" | "branch") => Decision::Allow,
            _ => Decision::Ask {
                summary: format!("git {target}"),
                untrusted: false,
            },
        },
        "edit" | "write" => match rules.mode {
            PermissionMode::Build => Decision::Allow,
            PermissionMode::Ask => Decision::Ask {
                summary: format!("{} {target}", call.name),
                untrusted: false,
            },
        },
        _ => Decision::Ask {
            summary: rule_key,
            untrusted: false,
        },
    }
}

fn extract_target(name: &str, input: &Value) -> String {
    match name {
        "shell" => input.get("command").and_then(Value::as_str).unwrap_or("").to_owned(),
        "web" => input
            .get("url")
            .or_else(|| input.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "git" => input.get("action").and_then(Value::as_str).unwrap_or("").to_owned(),
        _ => input.get("path").and_then(Value::as_str).unwrap_or("").to_owned(),
    }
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
