//! What happens in a session, in the words of the protocol, and the user's message in ours.

use std::path::Path;

use ez_client::reading::{TodoStatus, read_todo, subject};
use ez_protocol::{Event, ToolResult};
use serde_json::{Value, json};

use super::rpc::{Refusal, text};

/// Reads the message of a prompt. The files it names stay names: the model reads them itself.
pub(super) fn read_prompt(params: &Value) -> Result<String, Refusal> {
    let blocks = params.get("prompt").and_then(Value::as_array);
    let blocks = blocks.ok_or_else(|| Refusal::invalid("`prompt` must be a list"))?;
    let mut message = String::new();
    // Text beside a file it names is one sentence, so nothing goes between them.
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => message.push_str(text(block, "text")?),
            Some("resource_link") => message.push_str(&file_or_address(text(block, "uri")?)),
            Some("resource") => {
                let resource = block.get("resource").unwrap_or(&Value::Null);
                let name = file_or_address(text(resource, "uri")?);
                message.push_str(&name);
                if let Ok(content) = text(resource, "text") {
                    message.push_str(&format!("\n{}\n", fenced(content)));
                }
            }
            Some(kind) => return Err(Refusal::invalid(format!("ez cannot read `{kind}` in a prompt"))),
            None => return Err(Refusal::invalid("a part of the prompt has no type")),
        }
    }
    if message.trim().is_empty() {
        return Err(Refusal::invalid("the prompt is empty"));
    }
    Ok(message)
}

/// The path of a file, with the lines when the editor names some, or the address as it is.
fn file_or_address(uri: &str) -> String {
    let file = reqwest::Url::parse(uri).ok().filter(|url| url.scheme() == "file");
    let path = file.as_ref().and_then(|url| url.to_file_path().ok());
    match (path, file.as_ref().and_then(|url| url.fragment())) {
        (Some(path), Some(lines)) => format!("{} ({lines})", path.display()),
        (Some(path), None) => path.display().to_string(),
        (None, _) => uri.to_owned(),
    }
}

/// Text as it is, whatever marks it has: editors read what a tool says as Markdown.
pub(super) fn fenced(text: &str) -> String {
    let longest = text.split(|mark| mark != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{}\n{fence}", text.trim_end_matches('\n'))
}

/// A piece of text under this name.
pub(super) fn chunk(kind: &str, text: &str) -> Value {
    json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } })
}

/// Text in a tool call.
pub(super) fn content(text: &str) -> Value {
    json!({ "type": "content", "content": { "type": "text", "text": text } })
}

/// What an event shows in an editor. Most show nothing.
pub(super) fn updates(event: &Event, cwd: &Path) -> Vec<Value> {
    match event {
        Event::MessageUser { text, .. } => vec![chunk("user_message_chunk", text)],
        Event::ThinkingDelta { text, .. } => vec![chunk("agent_thought_chunk", text)],
        Event::MessageDelta { text, .. } => vec![chunk("agent_message_chunk", text)],
        Event::ToolCall {
            call_id, name, input, ..
        } => {
            let call = tool_call(call_id, name, input, cwd);
            let list = (name == "todo").then(|| to_do(input)).flatten();
            [call].into_iter().chain(list).collect()
        }
        Event::ToolResultEvent { call_id, result, .. } => vec![tool_result(call_id, result)],
        Event::SessionStarted { .. }
        | Event::MessageDone { .. }
        | Event::ReplyKept { .. }
        | Event::Status { .. }
        | Event::CodeErrors { .. }
        | Event::PlanChanged { .. }
        | Event::SessionError { .. }
        | Event::SessionRetrying { .. }
        | Event::TurnStopped { .. }
        | Event::SessionRewound { .. }
        | Event::SessionCompacted { .. }
        | Event::ModelSwitched { .. }
        | Event::ModelSteppedIn { .. }
        | Event::FilesChanged { .. } => Vec::new(),
    }
}

/// Whether a call shows what it changes, which its result must not take the place of.
pub(super) fn shows_change(name: &str) -> bool {
    matches!(name, "edit" | "write")
}

fn tool_call(id: &str, name: &str, input: &Value, cwd: &Path) -> Value {
    let (kind, verb) = match name {
        "read" => ("read", "Read"),
        "write" => ("edit", "Write"),
        "edit" => ("edit", "Edit"),
        "search" => ("search", "Search"),
        "shell" => ("execute", "Run"),
        "web" => ("fetch", "Web"),
        "todo" => ("think", "To-do list"),
        "plan" => ("think", "Plan"),
        "skill" => ("other", "Skill"),
        "git" => ("other", "Git"),
        other => ("other", other),
    };
    let title = match name {
        "plan" => verb.to_owned(),
        _ => format!("{verb} {}", subject(name, input)),
    };
    let mut call = json!({
        "sessionUpdate": "tool_call",
        "toolCallId": id,
        "title": title,
        "kind": kind,
        "status": "in_progress",
        "rawInput": input,
    });
    let path = input.get("path").and_then(Value::as_str);
    if let Some(path) = path.filter(|_| matches!(name, "read" | "write" | "edit")) {
        let path = cwd.join(path);
        call["locations"] = json!([{ "path": path }]);
        call["content"] = Value::Array(changes(input, &path));
    }
    call
}

/// What an edit replaces, and what a new text says.
fn changes(input: &Value, path: &Path) -> Vec<Value> {
    if let Ok(new) = text(input, "content") {
        return vec![content(&fenced(new))];
    }
    let edits = input.get("edits").and_then(Value::as_array).into_iter().flatten();
    let change = |edit: &Value| {
        let (old, new) = (text(edit, "old").ok()?, text(edit, "new").ok()?);
        Some(json!({ "type": "diff", "path": path, "oldText": old, "newText": new }))
    };
    edits.filter_map(change).collect()
}

fn to_do(input: &Value) -> Option<Value> {
    let entries: Vec<Value> = read_todo(input)?
        .into_iter()
        .map(|step| {
            let status = match step.status {
                TodoStatus::Pending => "pending",
                TodoStatus::InProgress => "in_progress",
                TodoStatus::Done => "completed",
            };
            json!({ "content": step.text, "priority": "medium", "status": status })
        })
        .collect();
    Some(json!({ "sessionUpdate": "plan", "entries": entries }))
}

fn tool_result(id: &str, result: &ToolResult) -> Value {
    let (status, said) = match result {
        ToolResult::Ok { output } => (
            "completed",
            output.as_str().map_or_else(|| output.to_string(), str::to_owned),
        ),
        ToolResult::Pictures { text, .. } => ("completed", text.clone()),
        ToolResult::Error { message } => ("failed", message.clone()),
    };
    let mut update = json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status });
    if !said.trim().is_empty() {
        update["content"] = json!([content(&fenced(&said))]);
    }
    update
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ez_protocol::{Event, ToolResult};
    use serde_json::{Value, json};

    use super::{fenced, read_prompt, updates};

    fn shown(name: &str, input: Value) -> Vec<Value> {
        let event = Event::ToolCall {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            name: name.to_owned(),
            input,
        };
        updates(&event, Path::new("/shop"))
    }

    #[test]
    fn a_prompt_names_its_files_by_their_paths() {
        let words = |text: &str| json!({ "type": "text", "text": text });
        let link = |uri: &str| json!({ "type": "resource_link", "name": "x", "uri": uri });
        let read = |blocks: Value| read_prompt(&json!({ "prompt": blocks })).ok();
        assert_eq!(
            read(json!([words("see "), link("https://a.dev/b"), words(" first")])),
            Some("see https://a.dev/b first".to_owned())
        );
        #[cfg(unix)]
        assert_eq!(
            read(json!([
                words("fix "),
                link("file:///shop/my%20cart.rs#L3:9"),
                words(" and "),
                link("file:///a")
            ])),
            Some("fix /shop/my cart.rs (L3:9) and /a".to_owned())
        );
        let pasted = json!({ "type": "resource", "resource": { "uri": "zed:///pasted", "text": "one\n" } });
        assert_eq!(read(json!([pasted])), Some("zed:///pasted\n```\none\n```\n".to_owned()));
        let image = json!({ "type": "image", "data": "", "mimeType": "image/png" });
        for refused in [json!([]), json!([words(" ")]), json!([image]), json!([{}]), json!("hi")] {
            assert_eq!(read(refused.clone()), None, "{refused}");
        }
    }

    #[test]
    fn an_edit_shows_its_change_and_its_file() {
        let edit = json!({ "path": "src/a.rs", "edits": [{ "old": "a", "new": "b" }] });
        let shown = shown("edit", edit);
        assert_eq!(shown[0]["title"], "Edit src/a.rs");
        assert_eq!(shown[0]["kind"], "edit");
        let path = Path::new("/shop").join("src/a.rs");
        assert_eq!(shown[0]["locations"], json!([{ "path": path }]));
        let change = json!([{ "type": "diff", "path": path, "oldText": "a", "newText": "b" }]);
        assert_eq!(shown[0]["content"], change);
    }

    #[test]
    fn the_to_do_list_is_the_plan_of_the_editor() {
        let list = json!({ "items": [
            { "text": "read", "status": "done" },
            { "text": "fix", "status": "in_progress" },
            { "text": "test", "status": "pending" },
        ] });
        let shown = shown("todo", list);
        assert_eq!(shown[1]["sessionUpdate"], "plan");
        let states: Vec<&Value> = shown[1]["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|step| &step["status"])
            .collect();
        assert_eq!(states, ["completed", "in_progress", "pending"]);
    }

    #[test]
    fn what_a_tool_says_is_shown_as_it_is() {
        assert_eq!(fenced("a\n"), "```\na\n```");
        assert_eq!(fenced("```\na\n```"), "````\n```\na\n```\n````");
        let result = |result| Event::ToolResultEvent {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            result,
        };
        let failed = result(ToolResult::Error {
            message: "no such file".to_owned(),
        });
        let shown = updates(&failed, Path::new("/shop"));
        assert_eq!(shown[0]["status"], "failed");
        assert_eq!(shown[0]["content"][0]["content"]["text"], "```\nno such file\n```");
        let silent = updates(&result(ToolResult::Ok { output: json!("") }), Path::new("/shop"));
        assert_eq!(silent[0].get("content"), None);
    }
}
