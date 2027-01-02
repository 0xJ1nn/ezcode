//! Builds JSON request bodies for the OpenAI Responses API (`/responses`).

use ez_protocol::{Effort, Image, Thinking, ToolResult};
use serde_json::{Value, json};

use crate::compat::model_requires_thinking;
use crate::image::data_url;
use crate::provider::{KeptReply, Message, Request};

/// Builds an OpenAI Responses API JSON request body.
pub fn responses_body(request: &Request) -> Value {
    responses_body_with(request, false)
}

/// Builds a Responses API JSON body tailored for ChatGPT subscription Codex routing when `chatgpt_codex` is true.
pub fn responses_body_with(request: &Request, chatgpt_codex: bool) -> Value {
    let mut instructions = Vec::new();
    let mut input = Vec::new();
    for message in &request.messages {
        match message {
            Message::System { text } => instructions.push(text.as_str()),
            Message::User { text } => {
                input.push(json!({ "role": "user", "content": text }));
            }
            Message::Image(image) => push_image(&mut input, image),
            Message::Model { text, calls, kept } => {
                if let Some(Value::Array(items)) = KeptReply::for_model(kept.as_ref(), &request.model) {
                    input.extend(items.iter().cloned());
                    continue;
                }
                if !text.is_empty() {
                    input.push(json!({ "role": "assistant", "content": text }));
                }
                for call in calls {
                    input.push(json!({
                        "type": "function_call",
                        "call_id": call.call_id,
                        "name": call.name,
                        "arguments": call.input.to_string(),
                    }));
                }
            }
            Message::Tool { call_id, result } => {
                let output = match result {
                    ToolResult::Ok { output } => match output {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    },
                    ToolResult::Pictures { text, .. } => text.clone(),
                    ToolResult::Error { message } => format!("Error: {message}"),
                };
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": output,
                }));
            }
        }
    }
    let mut body = json!({
        "model": request.model.id,
        "stream": true,
        // The conversation stays on this computer; reasoning comes back encrypted instead.
        "store": false,
        "input": input,
    });
    if !request.session_id.is_empty() {
        body["prompt_cache_key"] = Value::String(request.session_id.clone());
    }
    let effort = match request.thinking() {
        Thinking::Unsaid => None,
        Thinking::Off if model_requires_thinking(&request.model.id) => None,
        Thinking::Off => Some("none"),
        Thinking::On { level, .. } => level.map(Effort::name),
    };
    if let Some(effort) = effort {
        body["reasoning"] = json!({ "effort": effort, "summary": "auto" });
        body["include"] = json!(["reasoning.encrypted_content"]);
    }
    if !chatgpt_codex && let Some(max) = request.limits.max_output {
        body["max_output_tokens"] = json!(max);
    }
    if !instructions.is_empty() {
        body["instructions"] = Value::String(instructions.join("\n\n"));
    } else if chatgpt_codex {
        body["instructions"] = Value::String("You are a helpful coding assistant.".to_owned());
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|spec| {
                json!({
                    "type": "function",
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.input_schema,
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
    }
    body
}

/// Joins an image into the user message before it, or starts one when there is none.
fn push_image(input: &mut Vec<Value>, image: &Image) {
    let part = json!({ "type": "input_image", "image_url": data_url(image) });
    let Some(last) = input.last_mut().filter(|last| last["role"] == "user") else {
        input.push(json!({ "role": "user", "content": [part] }));
        return;
    };
    let content = last.get("content").cloned().unwrap_or(Value::Null);
    match content {
        Value::Array(mut parts) => {
            parts.push(part);
            last["content"] = Value::Array(parts);
        }
        Value::String(text) => {
            last["content"] = json!([
                { "type": "input_text", "text": text },
                part,
            ]);
        }
        _ => last["content"] = json!([part]),
    }
}

#[cfg(test)]
mod tests {
    use ez_protocol::{Effort, ModelId};

    use super::{responses_body, responses_body_with};
    use crate::provider::{Limits, Message, Request};

    fn sample_request() -> Request {
        Request {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            model: ModelId {
                provider: "openai".to_owned(),
                id: "gpt-5.4".to_owned(),
            },
            messages: vec![Message::User {
                text: "hello".to_owned(),
            }],
            tools: Vec::new(),
            effort: Effort::Medium,
            limits: Limits {
                max_output: Some(4096),
                ..Limits::default()
            },
        }
    }

    #[test]
    fn chatgpt_codex_payload_strips_max_output_tokens_and_ensures_instructions() {
        let req = sample_request();
        let api = responses_body(&req);
        assert_eq!(api["max_output_tokens"], 4096);
        assert!(api.get("instructions").is_none());

        let codex = responses_body_with(&req, true);
        assert!(codex.get("max_output_tokens").is_none());
        assert!(codex["instructions"].as_str().is_some_and(|s| !s.is_empty()));
    }
}
