//! Builds JSON request bodies for the Bedrock Converse API.

use ez_protocol::ToolResult;
use serde_json::{Value, json};

use crate::anthropic_request::add_thinking;
use crate::provider::{Message, Request};
use crate::turns::add_turn;

/// Builds a Bedrock Converse JSON request body.
pub fn bedrock_body(request: &Request) -> Value {
    let mut system = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system.push(json!({ "text": text })),
            Message::User { text } => add_turn(&mut messages, "user", "content", vec![json!({ "text": text })]),
            Message::Model { text, calls, .. } => {
                let mut content = Vec::new();
                if !text.is_empty() {
                    content.push(json!({ "text": text }));
                }
                for call in calls {
                    content.push(json!({
                        "toolUse": {
                            "toolUseId": call.call_id,
                            "name": call.name,
                            "input": call.input,
                        }
                    }));
                }
                add_turn(&mut messages, "assistant", "content", content);
            }
            Message::Tool { call_id, result } => {
                let (text, status) = match result {
                    ToolResult::Ok { output } => match output {
                        Value::String(s) => (s.clone(), "success"),
                        other => (other.to_string(), "success"),
                    },
                    ToolResult::Error { message } => (message.clone(), "error"),
                };
                add_turn(
                    &mut messages,
                    "user",
                    "content",
                    vec![json!({
                        "toolResult": {
                            "toolUseId": call_id,
                            "content": [{ "text": text }],
                            "status": status,
                        }
                    })],
                );
            }
        }
    }
    let mut body = json!({ "messages": messages });
    if !system.is_empty() {
        body["system"] = Value::Array(system);
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "toolSpec": {
                        "name": spec.name,
                        "description": spec.description,
                        "inputSchema": { "json": spec.input_schema },
                    }
                })
            })
            .collect();
        body["toolConfig"] = json!({ "tools": tools });
    }
    if request.model.id.contains("claude") {
        let mut fields = json!({});
        add_thinking(&mut fields, request.thinking());
        if fields["thinking"].is_object() {
            body["additionalModelRequestFields"] = fields;
        }
    }
    body
}
