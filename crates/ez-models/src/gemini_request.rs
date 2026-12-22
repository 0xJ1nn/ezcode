//! Builds JSON request bodies for the Gemini `generateContent` API.

use ez_protocol::ToolResult;
use serde_json::{Value, json};

use crate::provider::{Message, Request};

/// Builds a Gemini `generateContent` JSON request body.
pub fn gemini_body(request: &Request) -> Value {
    let mut system_parts = Vec::new();
    let mut contents = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system_parts.push(json!({ "text": text })),
            Message::User { text } => contents.push(json!({
                "role": "user",
                "parts": [{ "text": text }],
            })),
            Message::Model { text, calls } => {
                let mut parts = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({ "text": text }));
                }
                for call in calls {
                    parts.push(json!({
                        "functionCall": { "name": call.name, "args": call.input }
                    }));
                }
                contents.push(json!({ "role": "model", "parts": parts }));
            }
            Message::Tool { call_id, result } => {
                let response = match result {
                    ToolResult::Ok { output } => json!({ "output": output }),
                    ToolResult::Error { message } => json!({ "error": message }),
                };
                contents.push(json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": { "name": call_id, "response": response }
                    }],
                }));
            }
        }
    }
    let mut body = json!({ "contents": contents });
    if !system_parts.is_empty() {
        body["systemInstruction"] = json!({ "parts": system_parts });
    }
    if !request.tools.is_empty() {
        let decls: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.input_schema,
                })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": decls }]);
    }
    body
}
