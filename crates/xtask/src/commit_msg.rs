//! The commit message check: the `commit-msg` git hook refuses a message that breaks AGENTS.md.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// The commit types AGENTS.md accepts, as the word before the scope.
const TYPES: &[&str] = &[
    "feat", "fix", "perf", "refactor", "test", "docs", "build", "ci", "chore",
];

/// The longest first line accepted, in characters.
const MAX_LINE: usize = 72;

/// Checks the message file git passes to the hook, printing the rule when it fails.
pub fn run(path: Option<&str>) -> ExitCode {
    let Some(path) = path else {
        eprintln!("commit-msg needs the message file: cargo xtask commit-msg <file>");
        return ExitCode::FAILURE;
    };
    let message = match fs::read_to_string(path) {
        Ok(message) => message,
        Err(error) => {
            eprintln!("commit-msg: cannot read {path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let first = message.lines().next().unwrap_or_default().trim_end();
    let Some(problem) = check(first, &scopes()) else {
        return ExitCode::SUCCESS;
    };
    eprintln!("commit message: {problem}");
    eprintln!();
    eprintln!("The first line must be `type(scope): summary`, for example:");
    eprintln!("  build(repo): install the git hooks");
    eprintln!("  type: one of {}", TYPES.join(", "));
    eprintln!("  scope: a crate name without `ez-`, `repo` or `site`");
    eprintln!("  summary: lower case, no full stop, {MAX_LINE} characters at most");
    ExitCode::FAILURE
}

/// Returns what is wrong with the first line, or `None` when it follows the convention.
fn check(line: &str, scopes: &BTreeSet<String>) -> Option<String> {
    // git writes these itself, so the convention is not theirs to follow.
    if line.starts_with("Merge ") || line.starts_with("Revert ") {
        return None;
    }
    if line.is_empty() {
        return Some("the first line is empty".to_owned());
    }
    let length = line.chars().count();
    if length > MAX_LINE {
        return Some(format!(
            "the first line is {length} characters, over the limit of {MAX_LINE}"
        ));
    }
    let Some((header, summary)) = line.split_once(": ") else {
        return Some("the first line has no `: ` between the header and the summary".to_owned());
    };
    let Some((kind, scope)) = header
        .split_once('(')
        .and_then(|(kind, rest)| rest.strip_suffix(')').map(|scope| (kind, scope)))
    else {
        return Some(format!("`{header}` is not `type(scope)`"));
    };
    if !TYPES.contains(&kind) {
        return Some(format!("`{kind}` is not one of the commit types"));
    }
    if !scopes.contains(scope) {
        return Some(format!("`{scope}` is not a crate name, `repo` or `site`"));
    }
    if summary.is_empty() {
        return Some("the summary is empty".to_owned());
    }
    if summary.chars().any(char::is_uppercase) {
        return Some(format!("`{summary}` has a capital letter; the summary is lower case"));
    }
    if summary.ends_with('.') {
        return Some("the summary ends with a full stop".to_owned());
    }
    None
}

/// The scopes a commit may name: `repo`, `site`, and every crate without the `ez-` prefix.
///
/// The workspace is read at run time, so a new crate is accepted without a second list to keep.
/// `xtask` changes touch the repository rather than a product crate, so `repo` is its scope.
fn scopes() -> BTreeSet<String> {
    let mut scopes = BTreeSet::from(["repo".to_owned(), "site".to_owned()]);
    let Some(crates) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() else {
        return scopes;
    };
    let Ok(entries) = fs::read_dir(crates) else {
        return scopes;
    };
    for name in entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
    {
        if name == "xtask" {
            continue;
        }
        let scope = name.strip_prefix("ez-").unwrap_or(&name).to_owned();
        scopes.insert(scope);
    }
    scopes
}

#[cfg(test)]
mod tests {
    use super::{MAX_LINE, check};
    use std::collections::BTreeSet;

    /// The scopes a test message may name.
    fn scopes() -> BTreeSet<String> {
        BTreeSet::from(["repo".to_owned(), "site".to_owned(), "tools".to_owned()])
    }

    #[test]
    fn accepts_a_good_message() {
        assert_eq!(check("feat(tools): add the read tool", &scopes()), None);
    }

    #[test]
    fn accepts_a_merge_commit() {
        assert_eq!(check("Merge branch 'main' into ez-018-git-hooks", &scopes()), None);
    }

    #[test]
    fn accepts_a_revert_commit() {
        assert_eq!(check("Revert \"feat(tools): add the read tool\"", &scopes()), None);
    }

    #[test]
    fn refuses_an_empty_line() {
        assert!(check("", &scopes()).is_some());
    }

    #[test]
    fn refuses_an_unknown_type() {
        let problem = check("fixed(repo): install the hooks", &scopes()).unwrap_or_default();
        assert!(problem.contains("`fixed`"));
    }

    #[test]
    fn refuses_a_missing_scope() {
        let problem = check("feat: install the hooks", &scopes()).unwrap_or_default();
        assert!(problem.contains("`feat` is not `type(scope)`"));
    }

    #[test]
    fn refuses_an_unknown_scope() {
        let problem = check("feat(unknown): install the hooks", &scopes()).unwrap_or_default();
        assert!(problem.contains("`unknown`"));
    }

    #[test]
    fn refuses_a_capital_in_the_summary() {
        let problem = check("feat(repo): Install the hooks", &scopes()).unwrap_or_default();
        assert!(problem.contains("capital"));
    }

    #[test]
    fn refuses_a_full_stop() {
        let problem = check("feat(repo): install the hooks.", &scopes()).unwrap_or_default();
        assert!(problem.contains("full stop"));
    }

    #[test]
    fn refuses_a_line_without_a_colon() {
        let problem = check("feat(repo) install the hooks", &scopes()).unwrap_or_default();
        assert!(problem.contains("no `: `"));
    }

    #[test]
    fn accepts_the_longest_line() {
        let line = format!("feat(repo): {}", "a".repeat(MAX_LINE - "feat(repo): ".len()));
        assert_eq!(line.chars().count(), MAX_LINE);
        assert_eq!(check(&line, &scopes()), None);
    }

    #[test]
    fn refuses_a_line_over_the_limit() {
        let line = format!("feat(repo): {}", "a".repeat(MAX_LINE));
        assert!(check(&line, &scopes()).is_some());
    }
}
