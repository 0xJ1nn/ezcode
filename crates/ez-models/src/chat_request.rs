//! The request body every provider that speaks the OpenAI Chat Completions format accepts.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use ez_protocol::{Thinking, ToolResult};
use serde_json::{Map, Value, json};

use crate::chat_reasoning::give_back;
use crate::compat::{
    Compat, ThinkingFormat, anthropic_reasoning_is_mandatory, is_reasoning_model, model_requires_thinking,
};
use crate::image::data_url;
use crate::provider::{KeptReply, Message, Request, ToolCall, ToolSpec};

/// Builds the JSON body that asks for the request's next turn as a stream.
pub(crate) fn request_body(request: &Request, compat: &Compat) -> Value {
    let system_role = if compat.developer_role && is_reasoning_model(&request.model.id, &request.limits.thinks) {
        "developer"
    } else {
        "system"
    };
    let mut messages: Vec<Value> = Vec::new();
    for message in &request.messages {
        let body = message_body(message, request, compat, system_role);
        match messages.last_mut() {
            Some(last) if matches!(message, Message::Image(_)) && last["role"] == "user" => join(last, body),
            _ => messages.push(body),
        }
    }
    let mut body = json!({
        "model": &request.model.id,
        "messages": messages,
        "stream": true,
    });
    if let Some(max) = request.limits.max_output {
        body[compat.max_tokens_key()] = json!(max);
    }
    if compat.include_stream_usage {
        body["stream_options"] = json!({ "include_usage": true });
    }
    add_effort(&mut body, request, compat);
    // Some servers reject an empty tool list, so it is left out when there is nothing to call.
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(tool_body).collect();
    }
    body
}

/// Removes JSON Schema annotations that strict servers reject, such as `$schema` and `title`.
pub(crate) fn strip_schema_annotations(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("$schema");
            map.remove("title");
            for child in map.values_mut() {
                strip_schema_annotations(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_schema_annotations(item);
            }
        }
        _ => {}
    }
}

/// Says how hard to think, in the words of the server asked.
fn add_effort(body: &mut Value, request: &Request, compat: &Compat) {
    let thinking = request.thinking();
    match compat.thinking {
        ThinkingFormat::OpenAi => add_openai_effort(body, thinking, request, compat),
        ThinkingFormat::OpenRouter => add_openrouter_effort(body, thinking, request),
        ThinkingFormat::DeepSeek => add_deepseek_effort(body, thinking, compat),
        ThinkingFormat::Zai => add_zai_effort(body, thinking, request, compat),
        ThinkingFormat::Moonshot => add_moonshot_effort(body, thinking, request, compat),
        ThinkingFormat::Qwen => add_qwen_effort(body, thinking, request, compat),
        ThinkingFormat::Together => add_toggle_effort(body, thinking, "reasoning", "enabled"),
        ThinkingFormat::CloudflareWorkers => add_cloudflare_effort(body, thinking),
        ThinkingFormat::Omit => {}
    }
}

fn add_openai_effort(body: &mut Value, thinking: Thinking, request: &Request, compat: &Compat) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => {
            if compat.off_sends_none && !model_requires_thinking(&request.model.id) {
                body["reasoning_effort"] = json!("none");
            }
        }
        Thinking::On { level: Some(level), .. } => body["reasoning_effort"] = json!(level.name()),
        Thinking::On { level: None, .. } => {}
    }
}

fn add_openrouter_effort(body: &mut Value, thinking: Thinking, request: &Request) {
    let mandatory = anthropic_reasoning_is_mandatory(&request.model.id);
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => {
            if !mandatory {
                body["reasoning"] = json!({ "effort": "none" });
            }
        }
        Thinking::On { level: Some(level), .. } => {
            body["reasoning"] = json!({ "effort": level.name() });
        }
        Thinking::On {
            level: None,
            budget: Some(tokens),
        } => body["reasoning"] = json!({ "max_tokens": tokens }),
        Thinking::On {
            level: None,
            budget: None,
        } => {
            body["reasoning"] = json!({ "enabled": true });
        }
    }
}

fn add_deepseek_effort(body: &mut Value, thinking: Thinking, compat: &Compat) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => body["thinking"] = json!({ "type": "disabled" }),
        Thinking::On { level, .. } => {
            body["thinking"] = json!({ "type": "enabled" });
            if let Some(level) = level
                && compat.reasoning_effort
            {
                body["reasoning_effort"] = json!(level.name());
            }
        }
    }
}

fn add_zai_effort(body: &mut Value, thinking: Thinking, request: &Request, compat: &Compat) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => {
            if zai_requires_thinking(&request.model.id) {
                body["thinking"] = json!({ "type": "enabled", "clear_thinking": false });
                body["reasoning_effort"] = json!("low");
            } else {
                body["thinking"] = json!({ "type": "disabled" });
            }
        }
        Thinking::On { level, .. } => {
            body["thinking"] = json!({ "type": "enabled", "clear_thinking": false });
            if let Some(level) = level
                && compat.reasoning_effort
            {
                body["reasoning_effort"] = json!(level.name());
            }
        }
    }
}

fn zai_requires_thinking(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    ["glm-5.3", "glm-5-3", "glm-5p3", "glm-5.4", "glm-5-4", "glm-5p4"]
        .iter()
        .any(|name| lower.contains(name))
}

fn add_moonshot_effort(body: &mut Value, thinking: Thinking, request: &Request, compat: &Compat) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => body["thinking"] = json!({ "type": "disabled" }),
        Thinking::On { level: Some(level), .. } => {
            if compat.reasoning_effort {
                body["reasoning_effort"] = json!(level.name());
            }
        }
        Thinking::On { level: None, .. } => {
            let mut thinking = Map::new();
            thinking.insert("type".to_owned(), json!("enabled"));
            if request.model.id.to_ascii_lowercase().contains("k2") {
                thinking.insert("keep".to_owned(), json!("all"));
            }
            body["thinking"] = Value::Object(thinking);
        }
    }
}

fn add_qwen_effort(body: &mut Value, thinking: Thinking, request: &Request, compat: &Compat) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => body["enable_thinking"] = json!(false),
        Thinking::On { level, .. } => {
            body["enable_thinking"] = json!(true);
            if let Some(level) = level
                && compat.reasoning_effort
            {
                body["reasoning_effort"] = json!(level.name());
            }
            preserve_qwen_reasoning(body, &request.model.id);
        }
    }
}

fn preserve_qwen_reasoning(body: &mut Value, model: &str) {
    let lower = model.to_ascii_lowercase();
    if ["qwen3.6", "qwen3.7", "qwen3.8", "kimi-k2.6", "kimi-k2.7"]
        .iter()
        .any(|name| lower.contains(name))
    {
        body["preserve_thinking"] = json!(true);
    } else if lower.contains("glm-5") {
        body["clear_thinking"] = json!(false);
    }
}

fn add_toggle_effort(body: &mut Value, thinking: Thinking, outer: &str, key: &str) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => body[outer] = json!({ key: false }),
        Thinking::On { .. } => body[outer] = json!({ key: true }),
    }
}

fn add_cloudflare_effort(body: &mut Value, thinking: Thinking) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => {
            body["chat_template_kwargs"] = json!({ "enable_thinking": false, "thinking": false });
        }
        Thinking::On { .. } => {
            body["chat_template_kwargs"] = json!({ "enable_thinking": true, "thinking": true });
        }
    }
}

/// Puts an image into the message it belongs to: some servers refuse two messages of the user in a row.
fn join(message: &mut Value, mut image: Value) {
    let mut parts = match message["content"].take() {
        Value::Array(parts) => parts,
        text => vec![json!({ "type": "text", "text": text })],
    };
    parts.extend(image["content"].as_array_mut().into_iter().flat_map(std::mem::take));
    message["content"] = Value::Array(parts);
}

fn message_body(message: &Message, request: &Request, compat: &Compat, system_role: &str) -> Value {
    match message {
        Message::System { text } => json!({ "role": system_role, "content": text }),
        Message::User { text } => json!({ "role": "user", "content": text }),
        Message::Image(image) => {
            let part = json!({ "type": "image_url", "image_url": { "url": data_url(image) } });
            json!({ "role": "user", "content": [part] })
        }
        Message::Model { text, calls, kept } => {
            let mut message = if calls.is_empty() {
                json!({ "role": "assistant", "content": text })
            } else {
                let content = if text.is_empty() { Value::Null } else { json!(text) };
                let calls: Vec<Value> = calls.iter().map(|call| call_body(call, compat)).collect();
                json!({ "role": "assistant", "content": content, "tool_calls": calls })
            };
            give_back(
                &mut message,
                KeptReply::for_model(kept.as_ref(), &request.model),
                &request.model.id,
                compat,
            );
            message
        }
        Message::Tool { call_id, result } => {
            json!({
                "role": "tool",
                "tool_call_id": compat.normalize_tool_id(call_id),
                "content": tool_content(result),
            })
        }
    }
}

fn tool_content(result: &ToolResult) -> String {
    match result {
        // An empty result reads as a missing one, so the model is told there was no output.
        ToolResult::Ok {
            output: Value::String(text),
        } if text.is_empty() => "(no output)".to_owned(),
        ToolResult::Ok {
            output: Value::String(text),
        } => text.clone(),
        ToolResult::Ok { output } => output.to_string(),
        ToolResult::Pictures { text, .. } => text.clone(),
        ToolResult::Error { message } => format!("error: {message}"),
    }
}

fn call_body(call: &ToolCall, compat: &Compat) -> Value {
    // The format carries arguments as a string of JSON, not as an object.
    let function = json!({ "name": &call.name, "arguments": call.input.to_string() });
    let id = compat.normalize_tool_id(&call.call_id);
    json!({ "id": id, "type": "function", "function": function })
}

fn tool_body(tool: &ToolSpec) -> Value {
    let function = json!({
        "name": &tool.name,
        "description": &tool.description,
        "parameters": &tool.input_schema,
    });
    json!({ "type": "function", "function": function })
}
