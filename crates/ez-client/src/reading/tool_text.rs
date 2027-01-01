//! Readable text for a tool call: what it was asked to do, and what came back.

use serde_json::Value;

use crate::reading::todo_steps::{TodoItem, TodoStatus, read_todo};

/// Input fields that say what a call is about, the most telling first.
const SUBJECT: [&str; 6] = ["command", "path", "url", "query", "pattern", "action"];

/// What a call works on, in a few words: the file, the command, the address or the search.
pub fn subject(name: &str, input: &Value) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    if let Some(todo) = (name == "todo").then(|| read_todo(input)).flatten() {
        return todo_subject(&todo);
    }
    let text = match name {
        "search" => match (field("pattern").or_else(|| field("glob")), field("path")) {
            (Some(what), Some(place)) => format!("{what} in {place}"),
            (Some(only), None) | (None, Some(only)) => only.to_owned(),
            (None, None) => String::new(),
        },
        "skill" => [field("name"), field("arguments")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        "find_tools" => {
            let names = input.get("names").and_then(Value::as_array).into_iter().flatten();
            let names = names.filter_map(Value::as_str).chain(field("query"));
            names.collect::<Vec<_>>().join(", ")
        }
        "git" => [field("action"), field("path")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        _ => SUBJECT.iter().find_map(|key| field(key)).unwrap_or_default().to_owned(),
    };
    if text.is_empty() {
        return input.as_str().map_or_else(|| input.to_string(), str::to_owned);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How far the list is, and the step it is at.
fn todo_subject(todo: &[TodoItem]) -> String {
    let done = todo.iter().filter(|step| step.status == TodoStatus::Done).count();
    let count = format!("{done} of {}", todo.len());
    match todo.iter().find(|step| step.status == TodoStatus::InProgress) {
        Some(step) => format!("{count} · {}", step.text),
        None => count,
    }
}

/// A result as the tool printed it. Tabs become spaces, since a terminal cell cannot hold one.
pub fn output(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
        .replace('\t', "  ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{output, subject};

    #[test]
    fn names_what_each_tool_works_on() {
        assert_eq!(subject("read", &json!({"path": "src/a.rs", "limit": 20})), "src/a.rs");
        assert_eq!(subject("find_tools", &json!({"names": ["a__b", "a__c"]})), "a__b, a__c");
        assert_eq!(
            subject("find_tools", &json!({"query": "open an issue"})),
            "open an issue"
        );
        assert_eq!(
            subject("edit", &json!({"edits": [{"old": "a", "new": "b"}], "path": "a.js"})),
            "a.js"
        );
        assert_eq!(
            subject("shell", &json!({"command": "npm test \\\n  -- x"})),
            "npm test \\ -- x"
        );
        assert_eq!(
            subject("search", &json!({"pattern": "fn main", "path": "src"})),
            "fn main in src"
        );
        assert_eq!(subject("search", &json!({"glob": "*.rs"})), "*.rs");
        assert_eq!(subject("git", &json!({"action": "diff", "path": "a.rs"})), "diff a.rs");
        assert_eq!(
            subject("web", &json!({"action": "fetch", "url": "https://x.dev"})),
            "https://x.dev"
        );
    }

    #[test]
    fn shows_an_unknown_input_as_it_is() {
        assert_eq!(subject("other", &json!({"n": 1})), r#"{"n":1}"#);
    }

    #[test]
    fn unwraps_text_and_tabs() {
        assert_eq!(output(&json!("1\ta\n2\tb")), "1  a\n2  b");
        assert_eq!(output(&json!({"ok": true})), r#"{"ok":true}"#);
    }
}
