//! Decides whether a tool call runs, asks the user or is refused.

mod paths;
mod patterns;

use std::path::{Path, PathBuf};

use ez_protocol::{PermissionMode, PermissionRules, Question};
use paths::{file_name, plain_last_name, project_path, runs_later, slashes};
use patterns::matches_address;
pub use patterns::wildcard_match;
use serde_json::{Value, json};

use crate::agents_md::NAMES;
use crate::command_parts::command_parts;
use crate::command_spellings::spellings;
use crate::command_words::{could_match, is_open};
use crate::plan_mode::{CHANGES_NOTHING, NOT_PLANNING, PLAN};
use crate::question::question;

/// The tools that are part of ez. Anything else comes from outside, and the rules treat it with more care.
const BUILT_IN: [&str; 13] = [
    "edit",
    "find_tools",
    "git",
    "jobs",
    "plan",
    "read",
    "search",
    "shell",
    "skill",
    "todo",
    "use_tool",
    "web",
    "write",
];

/// Whether this tool is part of ez.
pub fn is_built_in(name: &str) -> bool {
    BUILT_IN.contains(&name)
}

/// Outcome of evaluating a pending tool call against active policy rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Proceed without asking the user.
    Allow,
    /// Proceed inside the sandbox.
    Fenced,
    /// Refuse immediately without running the tool.
    Deny {
        /// Plain explanation shown to the user and model.
        reason: String,
    },
    /// Prompt the user before running the tool.
    Ask(Question),
    /// Have the model check it, because this mode does not ask the user.
    Check(Question),
}

/// Metadata describing a tool invocation needing permission evaluation.
#[derive(Debug, Clone, Copy)]
pub struct CallCheck<'a> {
    /// Tool name, such as `read` or `linear__create_issue`.
    pub name: &'a str,
    /// JSON input arguments.
    pub input: &'a Value,
    /// The project directory, so one file is one path however it is written.
    pub cwd: &'a Path,
    /// True when the model read a web page or used an outside tool earlier in this turn.
    pub untrusted: bool,
    /// True when commands can run in the sandbox.
    pub sandbox: bool,
}

/// Evaluates whether a tool call should proceed, ask, or be refused.
pub fn check_permission(rules: &PermissionRules, call: CallCheck<'_>) -> Decision {
    let targets = targets(call);
    if let Some(reason) = targets.iter().find_map(|target| denial(rules, call.name, target)) {
        return Decision::Deny { reason };
    }
    let git_reads = |target: &String| matches!(target.as_str(), "status" | "diff" | "log" | "show" | "branch");
    let jobs_reads = |target: &String| matches!(target.as_str(), "list" | "output");
    let planning = rules.mode == PermissionMode::Plan;
    let refused = match call.name {
        PLAN if planning => return Decision::Allow,
        PLAN => Some(NOT_PLANNING),
        "edit" | "write" | "shell" if planning => Some(CHANGES_NOTHING),
        "git" if planning && !targets.iter().all(git_reads) => Some(CHANGES_NOTHING),
        "jobs" if planning && !targets.iter().all(jobs_reads) => Some(CHANGES_NOTHING),
        _ => None,
    };
    if let Some(reason) = refused {
        return Decision::Deny {
            reason: reason.to_owned(),
        };
    }
    if rules.mode == PermissionMode::Bypass {
        return Decision::Allow;
    }
    let ask = || {
        let question = question(call.name, targets.join(" → "), call.input, call.untrusted);
        match rules.mode {
            PermissionMode::Auto => Decision::Check(question),
            PermissionMode::Plan | PermissionMode::Ask | PermissionMode::Build | PermissionMode::Bypass => {
                Decision::Ask(question)
            }
        }
    };
    // A web page may try to steer the model, so after reading one a standing rule covers nothing.
    // Nor for a tool from outside in Plan mode: whether it changes something is not known.
    let unsure = planning && !BUILT_IN.contains(&call.name);
    if !call.untrusted && !unsure && targets.iter().all(|target| is_allowed(rules, call.name, target)) {
        return Decision::Allow;
    }
    let works_alone = matches!(rules.mode, PermissionMode::Build | PermissionMode::Auto);
    match call.name {
        "read" if targets.iter().any(|path| holds_secrets(path)) => ask(),
        // A call that still has this name says too little to run anything. The tool answers what is missing.
        "use_tool" => Decision::Allow,
        "read" | "search" | "skill" | "todo" | "find_tools" => Decision::Allow,
        "git" if targets.iter().all(git_reads) => Decision::Allow,
        "jobs" if targets.iter().all(jobs_reads) || works_alone => Decision::Allow,
        "edit" | "write"
            if targets
                .iter()
                .any(|path| holds_secrets(path) || is_instruction_file(path)) =>
        {
            ask()
        }
        "edit" | "write" if works_alone && !targets.iter().any(|path| runs_later(path)) => Decision::Allow,
        "shell" | "git" if works_alone && call.sandbox && !leaves_sandbox(call.input) => Decision::Fenced,
        "web" if rules.mode == PermissionMode::Auto => Decision::Allow,
        _ => ask(),
    }
}

/// Evaluates whether a command in the sandbox may reach a site. The rules for web addresses count for it.
pub(crate) fn check_site(rules: &PermissionRules, site: &str, command: &str, untrusted: bool) -> Decision {
    let covers = |patterns: &[String]| {
        // A program can speak either, so a rule for one page of a site covers nothing here.
        let addresses = [format!("https://{site}/"), format!("http://{site}/")];
        addresses.iter().any(|address| matches_any(patterns, "web", address))
    };
    if covers(&rules.deny) {
        return Decision::Deny {
            reason: format!("blocked by deny rule for `{site}`"),
        };
    }
    if rules.mode == PermissionMode::Bypass || (!untrusted && covers(&rules.allow)) {
        return Decision::Allow;
    }
    let question = question("site", site, &json!({ "command": command }), untrusted);
    match rules.mode {
        PermissionMode::Auto => Decision::Check(question),
        PermissionMode::Plan | PermissionMode::Ask | PermissionMode::Build | PermissionMode::Bypass => {
            Decision::Ask(question)
        }
    }
}

/// True when the model asks to run a command outside the sandbox, and says why.
pub(crate) fn leaves_sandbox(input: &Value) -> bool {
    let why = input.get("outside").and_then(Value::as_str);
    why.is_some_and(|why| !why.trim().is_empty())
}

/// True when a tool that comes across this file, given from the project's root, passes it over: a deny rule
/// covers it, or it holds secrets and nobody was asked.
pub fn is_closed(rules: &PermissionRules, path: &str) -> bool {
    let path = slashes(path);
    let asks = rules.mode != PermissionMode::Bypass && holds_secrets(&path) && !is_allowed(rules, "read", &path);
    asks || is_denied(rules, "read", &path)
}

/// Names of files that hold keys and passwords, for the read tool and the sandbox.
const SECRET_NAMES: [&str; 6] = [".env", ".env.*", ".netrc", "id_rsa", "id_ecdsa", "id_ed25519"];

/// Names of files with keys that builds and tests work with. Only the file tools ask about them.
const ASKED_NAMES: [&str; 7] = [
    "*.pem",
    "*.key",
    "*.p8",
    ".git-credentials",
    ".npmrc",
    ".pypirc",
    ".envrc",
];

/// Names of `.env` files that hold no values and stay readable.
const COPY_NAMES: [&str; 4] = [".env*.example", ".env*.sample", ".env*.template", ".env*.dist"];

/// Patterns a fenced command works from: secret names, copies, allowed paths and deny rules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClosedPatterns {
    /// Names of secret files, at the project root and in every folder.
    pub secrets: Vec<String>,
    /// Names of files that stay readable, such as templates.
    pub copies: Vec<String>,
    /// Paths from the project root that an allow rule keeps readable.
    pub allowed: Vec<String>,
    /// Patterns for paths a deny rule keeps closed.
    pub denied: Vec<String>,
}

/// The files and rules a fenced command applies, as patterns from the project's root.
pub fn closed_patterns(rules: &PermissionRules) -> ClosedPatterns {
    let allowed: Vec<String> = rules
        .allow
        .iter()
        .map(|rule| rule.strip_prefix("read ").unwrap_or(rule).to_owned())
        .collect();
    let mut denied = Vec::new();
    for rule in &rules.deny {
        if rule != "*" && !denied.contains(rule) {
            denied.push(rule.clone());
        }
        if let Some(rest) = rule.strip_prefix("read ")
            && !denied.iter().any(|seen| seen == rest)
        {
            denied.push(rest.to_owned());
        }
    }
    let closed = rules.mode == PermissionMode::Bypass || allowed.iter().any(|rule| rule == "*");
    let secrets = if closed {
        Vec::new()
    } else {
        SECRET_NAMES.iter().map(|name| (*name).to_owned()).collect()
    };
    ClosedPatterns {
        secrets,
        copies: COPY_NAMES.iter().map(|name| (*name).to_owned()).collect(),
        allowed,
        denied,
    }
}

/// True for a file that is there to hold keys and passwords, going by its name.
pub fn holds_secrets(path: &str) -> bool {
    let lower = path.to_ascii_lowercase().replace('\\', "/");
    let mut folders: Vec<&str> = lower.split('/').collect();
    let name = file_name(folders.pop().unwrap_or_default());
    if COPY_NAMES.iter().any(|pattern| wildcard_match(pattern, name)) {
        return false;
    }
    SECRET_NAMES
        .iter()
        .chain(&ASKED_NAMES)
        .any(|pattern| wildcard_match(pattern, name))
        || (name == "credentials.toml" && folders.contains(&".cargo"))
        || (matches!(name, "config" | "config.worktree") && folders.contains(&".git"))
}

/// True for a file that the next turn of a model or tool obeys as instructions.
fn is_instruction_file(path: &str) -> bool {
    let path = path.to_ascii_lowercase().replace('\\', "/");
    let path = plain_last_name(&path);
    NAMES.iter().any(|name| {
        let name = name.to_ascii_lowercase();
        path == name || path.ends_with(&format!("/{name}"))
    })
}

/// Why a call is refused, when it is.
fn denial(rules: &PermissionRules, name: &str, target: &str) -> Option<String> {
    if is_denied(rules, name, target) {
        return Some(format!("blocked by deny rule for `{name} {target}`"));
    }
    let hidden = (name == "shell").then(|| hidden_denial(rules, target)).flatten()?;
    Some(format!(
        "the deny rule `{hidden}` may cover `{target}`: it runs something that cannot be read ahead, such as a \
         variable, a substitution, a pattern or piped text. Write the command out, with quotes around \
         variables \
         and `./` in front of patterns."
    ))
}

/// A command is refused when any command inside it is, however it is written.
fn is_denied(rules: &PermissionRules, name: &str, target: &str) -> bool {
    if matches_any(&rules.deny, name, target) || (!is_built_in(name) && names_tool(&rules.deny, name)) {
        return true;
    }
    name == "shell"
        && spellings(target)
            .iter()
            .any(|command| matches_any(&rules.deny, name, command))
}

/// The rule for a command that could cover this one once the shell has filled in what it leaves open. A rule that
/// begins with `*` could cover anything, so it only counts for what is written.
fn hidden_denial<'r>(rules: &'r PermissionRules, target: &str) -> Option<&'r str> {
    let fold = |text: &str| {
        if cfg!(windows) {
            text.to_ascii_lowercase()
        } else {
            text.to_owned()
        }
    };
    let open: Vec<String> = spellings(target)
        .into_iter()
        .filter(|command| is_open(command))
        .map(|command| fold(&command))
        .collect();
    let commands = rules.deny.iter().filter(|rule| !is_for_another_tool(rule));
    commands.map(String::as_str).find(|rule| {
        let rule = rule.strip_prefix("shell ").unwrap_or(rule);
        !rule.starts_with('*') && open.iter().any(|command| could_match(&fold(rule), command))
    })
}

fn is_for_another_tool(rule: &str) -> bool {
    rule.split(' ')
        .next()
        .is_some_and(|first| first.contains("://") || first.contains("__"))
        || [
            "edit ", "plan ", "read ", "search ", "skill ", "todo ", "web ", "write ",
        ]
        .iter()
        .any(|tool| rule.starts_with(tool))
}

/// A command is allowed when it is written out in a rule, or when every command inside it is allowed.
fn is_allowed(rules: &PermissionRules, name: &str, target: &str) -> bool {
    // A rule for a folder is meant for our own tools. What another one does with a path is not known.
    if !is_built_in(name) {
        return names_tool(&rules.allow, name);
    }
    if name != "shell" || rules.allow.iter().any(|rule| rule == target || rule == "*") {
        return matches_any(&rules.allow, name, target);
    }
    let command = command_parts(target);
    !command.hides_more
        && !command.parts.is_empty()
        && command.parts.iter().all(|part| matches_any(&rules.allow, name, part))
}

/// Whether a rule names this outside tool, such as `linear__*`.
fn names_tool(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|pattern| wildcard_match(pattern, name))
}

fn matches_any(patterns: &[String], name: &str, target: &str) -> bool {
    if name == "web" {
        return patterns.iter().any(|pattern| matches_address(pattern, target));
    }
    let path = !matches!(name, "shell" | "git");
    let fold = (path || name == "shell") && cfg!(windows);
    let normal = |text: &str| {
        let text = if path { slashes(text) } else { text.to_owned() };
        if fold { text.to_ascii_lowercase() } else { text }
    };
    let target = normal(target);
    let key = normal(&format!("{name} {target}"));
    patterns.iter().any(|pattern| {
        let pattern = normal(pattern);
        wildcard_match(&pattern, &target) || wildcard_match(&pattern, &key)
    })
}

/// What a rule is matched against: the command, address or path, and the file behind a path that is a link.
fn targets(call: CallCheck<'_>) -> Vec<String> {
    let text = |key: &str| call.input.get(key).and_then(Value::as_str);
    match call.name {
        "shell" => vec![text("command").unwrap_or_default().trim().to_owned()],
        "web" => vec![text("url").or_else(|| text("query")).unwrap_or_default().to_owned()],
        "git" | "jobs" => vec![text("action").unwrap_or_default().to_owned()],
        _ => {
            let Some(path) = text("path") else {
                return vec![String::new()];
            };
            let mut found = vec![project_path(call.cwd, path)];
            found.extend(real_path(call.cwd, path).filter(|real| *real != found[0]));
            found
        }
    }
}

/// Where a path leads once links are followed and names are spelled as they are on disk.
fn real_path(cwd: &Path, path: &str) -> Option<String> {
    let real = real_path_of(cwd, path)?;
    let root = cwd.canonicalize().ok()?;
    Some(project_path(&root, &real.display().to_string()))
}

/// The full path a path leads to, resolving links in its folders and any existing tail.
pub(crate) fn real_path_of(cwd: &Path, path: &str) -> Option<PathBuf> {
    let whole = cwd.join(path);
    // The last parts of a path to write may not exist yet.
    let known = whole
        .ancestors()
        .find_map(|part| Some((part, part.canonicalize().ok()?)));
    let (part, real) = known?;
    Some(real.join(whole.strip_prefix(part).ok()?))
}
