//! Builds JSON request bodies for the Gemini `generateContent` API.

use std::collections::HashMap;

use ez_protocol::{Thinking, ToolResult};
use serde_json::{Value, json};

use crate::provider::{KeptReply, Message, Request, ToolCall};
use crate::turns::add_turn;

/// Stands in for the signature of a call another model made, which Gemini 3 and later refuse without one.
const UNSIGNED: &str = "skip_thought_signature_validator";

/// Builds a Gemini `generateContent` JSON request body.
pub fn gemini_body(request: &Request) -> Value {
    let mut system_parts = Vec::new();
    let mut contents = Vec::new();
    let mut calls: HashMap<&str, &str> = HashMap::new();
    let turn = request
        .messages
        .iter()
        .rposition(|message| matches!(message, Message::User { .. }));
    for (at, message) in request.messages.iter().enumerate() {
        match message {
            Message::System { text } => system_parts.push(json!({ "text": text })),
            Message::User { text } => add_turn(&mut contents, "user", "parts", vec![json!({ "text": text })]),
            Message::Image(image) => {
                let part = json!({ "inlineData": { "mimeType": image.media_type, "data": image.data } });
                add_turn(&mut contents, "user", "parts", vec![part]);
            }
            Message::Model {
                text,
                calls: made,
                kept,
            } => {
                calls.extend(made.iter().map(|call| (call.call_id.as_str(), call.name.as_str())));
                let parts = match KeptReply::for_model(kept.as_ref(), &request.model) {
                    Some(Value::Array(parts)) => parts.clone(),
                    _ => model_parts(text, made, turn.is_some_and(|turn| at > turn)),
                };
                add_turn(&mut contents, "model", "parts", parts);
            }
            Message::Tool { call_id, result } => {
                let response = match result {
                    ToolResult::Ok { output } => json!({ "output": output }),
                    ToolResult::Pictures { text, .. } => json!({ "output": text }),
                    ToolResult::Error { message } => json!({ "error": message }),
                };
                let name = calls.get(call_id.as_str()).copied().unwrap_or(call_id);
                let mut answer = json!({ "name": name, "response": response });
                if was_named(&contents, call_id) {
                    answer["id"] = json!(call_id);
                }
                add_turn(
                    &mut contents,
                    "user",
                    "parts",
                    vec![json!({ "functionResponse": answer })],
                );
            }
        }
    }
    let mut body = json!({ "contents": contents });
    let mut generation = serde_json::Map::new();
    if let Some(max) = request.limits.max_output {
        generation.insert("maxOutputTokens".to_owned(), json!(max));
    }
    let thinking = match request.thinking() {
        Thinking::Unsaid => None,
        Thinking::Off => Some(json!({ "thinkingBudget": 0 })),
        Thinking::On { level: Some(level), .. } => {
            Some(json!({ "thinkingLevel": level.name().to_uppercase(), "includeThoughts": true }))
        }
        Thinking::On { budget, .. } => {
            budget.map(|budget| json!({ "thinkingBudget": budget, "includeThoughts": true }))
        }
    };
    if let Some(thinking) = thinking {
        generation.insert("thinkingConfig".to_owned(), thinking);
    }
    if !generation.is_empty() {
        body["generationConfig"] = Value::Object(generation);
    }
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
                    "parametersJsonSchema": spec.input_schema,
                })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": decls }]);
    }
    body
}

/// A reply built from its text and calls. In the turn that is still running, the first call needs a signature.
fn model_parts(text: &str, calls: &[ToolCall], running: bool) -> Vec<Value> {
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(json!({ "text": text }));
    }
    for (index, call) in calls.iter().enumerate() {
        let mut part = json!({ "functionCall": { "name": call.name, "args": call.input } });
        if running && index == 0 {
            part["thoughtSignature"] = json!(UNSIGNED);
        }
        parts.push(part);
    }
    parts
}

/// Whether a call in the contents carries this id. An answer may name only an id the call had.
fn was_named(contents: &[Value], call_id: &str) -> bool {
    let parts = contents
        .iter()
        .rev()
        .filter_map(|turn| turn["parts"].as_array())
        .flatten();
    parts.into_iter().any(|part| part["functionCall"]["id"] == call_id)
}
