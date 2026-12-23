//! What the user is asked before a tool call runs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::permissions::leaves_sandbox;
use crate::visible_text::visible_text;

/// One tool call waiting for the user's word, in the words the screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// What it does, as in "wants to run".
    pub verb: String,
    /// The command, file or address it does it to. "Always" allows exactly this.
    pub target: String,
    /// The rest of what it would do, line by line: the message of a commit, the text of an edit.
    pub detail: Vec<String>,
    /// True when the model read a web page earlier in this turn, so "always" is not offered.
    pub untrusted: bool,
}

impl Question {
    /// Describes a call to `name` on `target`.
    pub fn new(name: &str, target: impl Into<String>, input: &Value, untrusted: bool) -> Self {
        let target = target.into();
        let (verb, target) = match name {
            "shell" if leaves_sandbox(input) => ("run outside the sandbox", target),
            "shell" => ("run", target),
            "edit" | "write" => (if name == "edit" { "edit" } else { "write" }, target),
            "read" => ("read", target),
            "web" if input["action"] == "search" => ("search the web for", target),
            "web" => ("open", target),
            "site" => ("reach", target),
            "git" => ("run", format!("git {target}")),
            _ => ("use", format!("{name} {target}").trim().to_owned()),
        };
        Self {
            verb: verb.to_owned(),
            target: visible_text(&target),
            detail: detail(name, input).iter().map(|line| visible_text(line)).collect(),
            untrusted,
        }
    }
}

fn detail(name: &str, input: &Value) -> Vec<String> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default();
    let marked =
        |mark: &'static str, body: &str| -> Vec<String> { body.lines().map(|line| format!("{mark}{line}")).collect() };
    match name {
        "site" => vec![format!("from: {}", text("command"))],
        "shell" => text("outside").lines().map(|why| format!("because: {why}")).collect(),
        "write" => marked("+ ", text("content")),
        "edit" => input
            .get("edits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|edit| {
                let part = |key: &str| edit.get(key).and_then(Value::as_str).unwrap_or_default();
                let mut lines = marked("- ", part("old"));
                lines.extend(marked("+ ", part("new")));
                lines
            })
            .collect(),
        "git" => {
            let paths = input.get("paths").and_then(Value::as_array).into_iter().flatten();
            let paths = paths.filter_map(Value::as_str).map(str::to_owned);
            text("message").lines().map(str::to_owned).chain(paths).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::Question;
    use serde_json::json;

    #[test]
    fn a_question_shows_everything_the_call_would_do() {
        let commit = Question::new("git", "commit", &json!({ "message": "one\ntwo" }), false);
        assert_eq!((commit.verb.as_str(), commit.target.as_str()), ("run", "git commit"));
        assert_eq!(commit.detail, ["one", "two"]);
        let edit = Question::new(
            "edit",
            "a.rs",
            &json!({ "edits": [{ "old": "x", "new": "y\nz" }] }),
            false,
        );
        assert_eq!(edit.detail, ["- x", "+ y", "+ z"]);
        let web = |action: &str| Question::new("web", "x", &json!({ "action": action }), false).verb;
        assert_eq!([web("fetch"), web("search")], ["open", "search the web for"]);
        let hidden = Question::new("shell", "ls \u{202e}x", &json!({}), false);
        assert_eq!(hidden.target, "ls \\u{202e}x");
    }
}
