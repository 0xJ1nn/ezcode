//! Builds JSON request bodies for the Anthropic Messages API with cache breakpoints.

use ez_protocol::ToolResult;
use serde_json::{Value, json};

use crate::provider::{Message, Request};

/// Builds an Anthropic Messages JSON body with ephemeral cache breakpoints on system and tools.
pub fn anthropic_body(request: &Request, max_tokens: u64) -> Value {
    let mut system_blocks = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system_blocks.push(json!({ "type": "text", "text": text })),
            Message::User { text } => {
                messages.push(json!({ "role": "user", "content": [{ "type": "text", "text": text }] }));
            }
            Message::Model { text, calls } => {
                let mut content = Vec::new();
                if !text.is_empty() {
                    content.push(json!({ "type": "text", "text": text }));
                }
                for call in calls {
                    content.push(json!({
                        "type": "tool_use",
                        "id": call.call_id,
                        "name": call.name,
                        "input": call.input,
                    }));
                }
                messages.push(json!({ "role": "assistant", "content": content }));
            }
            Message::Tool { call_id, result } => {
                let (content, is_error) = match result {
                    ToolResult::Ok { output } => match output {
                        Value::String(text) => (text.clone(), false),
                        other => (other.to_string(), false),
                    },
                    ToolResult::Error { message } => (message.clone(), true),
                };
                messages.push(json!({
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": call_id,
                        "content": content,
                        "is_error": is_error,
                    }],
                }));
            }
        }
    }
    if let Some(last) = system_blocks.last_mut().and_then(Value::as_object_mut) {
        last.insert("cache_control".to_owned(), json!({ "type": "ephemeral" }));
    }
    let mut body = json!({
        "model": request.model.id,
        "max_tokens": max_tokens,
        "stream": true,
        "messages": messages,
    });
    if !system_blocks.is_empty() {
        body["system"] = Value::Array(system_blocks);
    }
    if !request.tools.is_empty() {
        let mut tools: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "name": spec.name,
                    "description": spec.description,
                    "input_schema": spec.input_schema,
                })
            })
            .collect();
        if let Some(last) = tools.last_mut().and_then(Value::as_object_mut) {
            last.insert("cache_control".to_owned(), json!({ "type": "ephemeral" }));
        }
        body["tools"] = Value::Array(tools);
    }
    body
}
