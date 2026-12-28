//! Builds JSON request bodies for the Bedrock Converse API.

use ez_protocol::ToolResult;
use serde_json::{Value, json};

use crate::anthropic_request::{CACHED_TURNS, add_thinking};
use crate::provider::{KeptReply, Message, Request};
use crate::turns::add_turn;

/// Builds a Bedrock Converse JSON request body.
pub fn bedrock_body(request: &Request) -> Value {
    let mut system = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system.push(json!({ "text": text })),
            Message::User { text } => add_turn(&mut messages, "user", "content", vec![json!({ "text": text })]),
            Message::Image(image) => {
                let format = image.media_type.name();
                let block = json!({ "image": { "format": format, "source": { "bytes": image.data } } });
                add_turn(&mut messages, "user", "content", vec![block]);
            }
            Message::Model { text, calls, kept } => {
                if let Some(Value::Array(blocks)) = KeptReply::for_model(kept.as_ref(), &request.model) {
                    add_turn(&mut messages, "assistant", "content", blocks.clone());
                    continue;
                }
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
                    ToolResult::Pictures { text, .. } => (text.clone(), "success"),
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
    if let Some(max) = request.limits.max_output {
        body["inferenceConfig"] = json!({ "maxTokens": max });
    }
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
    if request.model.id.to_ascii_lowercase().contains("claude") {
        mark_cached(&mut body);
        let mut fields = json!({});
        add_thinking(&mut fields, request.thinking(), &request.model.id);
        if fields["thinking"].is_object() {
            body["additionalModelRequestFields"] = fields;
        }
    }
    body
}

/// Marks what the next request will say again: tools, system prompt and the last two turns of the user.
fn mark_cached(body: &mut Value) {
    let point = || json!({ "cachePoint": { "type": "default" } });
    for path in ["/system", "/toolConfig/tools"] {
        if let Some(list) = body.pointer_mut(path).and_then(Value::as_array_mut) {
            list.push(point());
        }
    }
    let turns = body["messages"].as_array_mut().into_iter().flatten().rev();
    for turn in turns.filter(|turn| turn["role"] == "user").take(CACHED_TURNS) {
        if let Some(content) = turn["content"].as_array_mut() {
            content.push(point());
        }
    }
}
