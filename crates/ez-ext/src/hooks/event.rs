//! What a hook hears: the event as JSON, with the names other coding tools give things.

use ez_core::{HeardCall, Moment, Scene};
use ez_protocol::PermissionMode;
use serde_json::{Value, json};

/// Between the server and the tool in our name of an outside tool, and in the shared one.
const BETWEEN: &str = "__";

/// The kind of a moment, without what it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum About {
    SessionStart,
    BeforeTool,
    AfterTool,
    Stop,
}

impl From<Moment<'_>> for About {
    fn from(moment: Moment<'_>) -> Self {
        match moment {
            Moment::SessionStart { .. } => Self::SessionStart,
            Moment::BeforeTool(_) => Self::BeforeTool,
            Moment::AfterTool(..) => Self::AfterTool,
            Moment::Stop { .. } => Self::Stop,
        }
    }
}

/// What a matcher is compared with. Empty where there is nothing to tell apart.
pub(super) fn names(moment: Moment<'_>) -> Vec<String> {
    match moment {
        Moment::SessionStart { again } => vec![source(again).to_owned()],
        Moment::BeforeTool(call) | Moment::AfterTool(call, _) => vec![call.name.to_owned(), shared_name(call)],
        Moment::Stop { .. } => Vec::new(),
    }
}

/// The event.
pub(super) fn json(scene: Scene<'_>, moment: Moment<'_>) -> Value {
    let mut event = json!({
        "session_id": scene.session_id,
        "cwd": scene.cwd,
        "model": scene.model.id,
        "permission_mode": match scene.mode {
            PermissionMode::Plan => "plan",
            PermissionMode::Ask => "default",
            PermissionMode::Build => "acceptEdits",
            PermissionMode::Auto => "auto",
            PermissionMode::Bypass => "bypassPermissions",
        },
    });
    match moment {
        Moment::SessionStart { again } => {
            event["hook_event_name"] = json!("SessionStart");
            event["source"] = json!(source(again));
        }
        Moment::BeforeTool(call) => {
            event["hook_event_name"] = json!("PreToolUse");
            tell_call(&mut event, scene, call);
        }
        Moment::AfterTool(call, output) => {
            event["hook_event_name"] = json!("PostToolUse");
            tell_call(&mut event, scene, call);
            event["tool_response"] = output.clone();
        }
        Moment::Stop { again, said } => {
            event["hook_event_name"] = json!("Stop");
            event["stop_hook_active"] = json!(again);
            event["last_assistant_message"] = json!(said);
        }
    }
    event
}

fn source(again: bool) -> &'static str {
    if again { "resume" } else { "startup" }
}

fn tell_call(event: &mut Value, scene: Scene<'_>, call: HeardCall<'_>) {
    event["tool_name"] = json!(shared_name(call));
    event["tool_use_id"] = json!(call.id);
    event["tool_input"] = call.input.clone();
    if matches!(call.name, "read" | "edit" | "write")
        && let Some(path) = call.input.get("path").and_then(Value::as_str)
    {
        event["tool_input"]["file_path"] = json!(scene.cwd.join(path));
    }
}

fn shared_name(call: HeardCall<'_>) -> String {
    let name = match call.name {
        "shell" => "Bash",
        "read" => "Read",
        "edit" => "Edit",
        "write" => "Write",
        "search" => "Grep",
        "web" if call.input["action"] == "search" => "WebSearch",
        "web" => "WebFetch",
        outside if outside.contains(BETWEEN) => return format!("mcp{BETWEEN}{outside}"),
        own => own,
    };
    name.to_owned()
}
