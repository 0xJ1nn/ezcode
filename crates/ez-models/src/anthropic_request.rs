//! Builds JSON request bodies for the Anthropic Messages API with cache breakpoints.

use ez_protocol::{Thinking, ToolResult};
use serde_json::{Value, json};

use crate::compat::anthropic_requires_thinking;
use crate::provider::{KeptReply, Message, Request};
use crate::turns::add_turn;

/// How many turns of the user are marked. With the tools and the system prompt that makes four, the most allowed.
pub(crate) const CACHED_TURNS: usize = 2;

/// The longest reply asked for when the catalog does not know the model. Every current Claude model can.
const MAX_OUTPUT: u64 = 32_000;

/// Builds an Anthropic Messages JSON body with ephemeral cache breakpoints on tools, system and conversation.
pub fn anthropic_body(request: &Request) -> Value {
    let mut system_blocks = Vec::new();
    let mut messages = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => system_blocks.push(json!({ "type": "text", "text": text })),
            Message::User { text } => {
                add_turn(
                    &mut messages,
                    "user",
                    "content",
                    vec![json!({ "type": "text", "text": text })],
                );
            }
            Message::Image(image) => {
                let source = json!({ "type": "base64", "media_type": image.media_type, "data": image.data });
                let block = json!({ "type": "image", "source": source });
                add_turn(&mut messages, "user", "content", vec![block]);
            }
            Message::Model { text, calls, kept } => {
                if let Some(Value::Array(blocks)) = KeptReply::for_model(kept.as_ref(), &request.model) {
                    add_turn(&mut messages, "assistant", "content", blocks.clone());
                    continue;
                }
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
                add_turn(&mut messages, "assistant", "content", content);
            }
            Message::Tool { call_id, result } => {
                let (content, is_error) = match result {
                    ToolResult::Ok { output } => match output {
                        Value::String(text) => (text.clone(), false),
                        other => (other.to_string(), false),
                    },
                    ToolResult::Pictures { text, .. } => (text.clone(), false),
                    ToolResult::Error { message } => (message.clone(), true),
                };
                add_turn(
                    &mut messages,
                    "user",
                    "content",
                    vec![json!({
                        "type": "tool_result",
                        "tool_use_id": call_id,
                        "content": content,
                        "is_error": is_error,
                    })],
                );
            }
        }
    }
    if let Some(last) = system_blocks.last_mut().and_then(Value::as_object_mut) {
        last.insert("cache_control".to_owned(), json!({ "type": "ephemeral" }));
    }
    mark_history(&mut messages);
    let output = request.limits.max_output.unwrap_or(MAX_OUTPUT);
    let max_tokens = match request.limits.context_window {
        Some(window) if window > 1 => output.min(window - 1),
        _ => output,
    };
    let mut body = json!({
        "model": request.model.id,
        "max_tokens": max_tokens,
        "stream": true,
        "messages": messages,
    });
    add_thinking(&mut body, request.thinking(), &request.model.id);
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

/// Marks the last two turns of the user, so the next request finds what this one wrote to the cache.
fn mark_history(messages: &mut [Value]) {
    let asked = messages.iter_mut().rev().filter(|turn| turn["role"] == "user");
    for turn in asked.take(CACHED_TURNS) {
        let last = turn["content"].as_array_mut().and_then(|blocks| blocks.last_mut());
        if let Some(block) = last
            && block["text"] != ""
        {
            block["cache_control"] = json!({ "type": "ephemeral" });
        }
    }
}

/// Asks a Claude model to think, and to say what it thought: newer ones leave that out unless asked.
pub(crate) fn add_thinking(fields: &mut Value, thinking: Thinking, model: &str) {
    match thinking {
        Thinking::Unsaid => {}
        Thinking::Off => {
            // Adaptive Claude families and Kimi reject a disabled block; let the server default apply.
            if !anthropic_requires_thinking(model) {
                fields["thinking"] = json!({ "type": "disabled" });
            }
        }
        Thinking::On { level, budget } => {
            fields["thinking"] = match budget {
                Some(tokens) => json!({ "type": "enabled", "budget_tokens": tokens }),
                None => json!({ "type": "adaptive", "display": "summarized" }),
            };
            if let Some(level) = level {
                fields["output_config"] = json!({ "effort": level.name() });
            }
        }
    }
}
