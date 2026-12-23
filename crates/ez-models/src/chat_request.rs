//! The request body every provider that speaks the OpenAI Chat Completions format accepts.
//!
//! Ported from pi's `packages/ai/src/api/openai-completions.ts` (commit 14b2f72c509293ca8dc9f947a4a5a5ef7cfbfc7c), MIT, Copyright (c) Earendil Inc. See `docs/third-party.md`.

use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};

use crate::chat_reasoning::give_back;
use crate::effort::Thinking;
use crate::image::data_url;
use crate::provider::{KeptReply, Message, Request, ToolCall, ToolSpec};

/// Whether to request token usage in the final server-sent event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamUsage {
    /// Include `stream_options.include_usage` (OpenAI, DeepSeek, Kimi and most gateways).
    Include,
    /// Omit `stream_options` for servers that reject it.
    Omit,
}

/// Builds the JSON body that asks for the request's next turn as a stream.
pub(crate) fn request_body(request: &Request, usage: StreamUsage) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    for message in &request.messages {
        let body = message_body(message, &request.model);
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
    if usage == StreamUsage::Include {
        body["stream_options"] = json!({ "include_usage": true });
    }
    add_effort(&mut body, request);
    // Some servers reject an empty tool list, so it is left out when there is nothing to call.
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(tool_body).collect();
    }
    body
}

/// Says how hard to think, in the words of the server asked.
fn add_effort(body: &mut Value, request: &Request) {
    let effort = match request.thinking() {
        Thinking::Unsaid => return,
        Thinking::Off => "none",
        Thinking::On { level: Some(level), .. } => level.name(),
        Thinking::On { level: None, .. } => return,
    };
    match request.model.provider.as_str() {
        "openrouter" => body["reasoning"] = json!({ "effort": effort }),
        "deepseek" if effort == "none" => body["thinking"] = json!({ "type": "disabled" }),
        "deepseek" => {
            body["thinking"] = json!({ "type": "enabled" });
            body["reasoning_effort"] = json!(effort);
        }
        _ => body["reasoning_effort"] = json!(effort),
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

fn message_body(message: &Message, model: &ModelId) -> Value {
    match message {
        Message::System { text } => json!({ "role": "system", "content": text }),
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
                let calls: Vec<Value> = calls.iter().map(call_body).collect();
                json!({ "role": "assistant", "content": content, "tool_calls": calls })
            };
            give_back(&mut message, KeptReply::for_model(kept.as_ref(), model), &model.id);
            message
        }
        Message::Tool { call_id, result } => {
            let content = match result {
                // An empty result reads as a missing one, so the model is told there was no output.
                ToolResult::Ok {
                    output: Value::String(text),
                } if text.is_empty() => "(no output)".to_owned(),
                ToolResult::Ok {
                    output: Value::String(text),
                } => text.clone(),
                ToolResult::Ok { output } => output.to_string(),
                ToolResult::Error { message } => format!("error: {message}"),
            };
            json!({ "role": "tool", "tool_call_id": call_id, "content": content })
        }
    }
}

fn call_body(call: &ToolCall) -> Value {
    // The format carries arguments as a string of JSON, not as an object.
    let function = json!({ "name": &call.name, "arguments": call.input.to_string() });
    json!({ "id": &call.call_id, "type": "function", "function": function })
}

fn tool_body(tool: &ToolSpec) -> Value {
    let function = json!({
        "name": &tool.name,
        "description": &tool.description,
        "parameters": &tool.input_schema,
    });
    json!({ "type": "function", "function": function })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{StreamUsage, request_body};
    use crate::effort::{Effort, Thinks};
    use crate::provider::{Message, Request, ToolCall, ToolSpec};
    use ez_protocol::{Image, ImageType, ModelId, ToolResult};
    use serde_json::{Value, json};

    fn request(messages: Vec<Message>) -> Request {
        Request {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            model: ModelId {
                provider: "openai".to_owned(),
                id: "gpt-5".to_owned(),
            },
            messages,
            tools: Vec::new(),
            effort: crate::effort::Effort::Medium,
            limits: crate::provider::Limits::default(),
        }
    }

    fn read_call(call_id: &str, path: &str) -> ToolCall {
        ToolCall {
            call_id: call_id.to_owned(),
            name: "read".to_owned(),
            input: json!({ "path": path }),
        }
    }

    fn result(result: ToolResult) -> Value {
        let body = request_body(
            &request(vec![Message::Tool {
                call_id: "call_1".to_owned(),
                result,
            }]),
            StreamUsage::Include,
        );
        body["messages"][0].clone()
    }

    #[test]
    fn a_conversation_with_parallel_calls_keeps_every_message_in_order() {
        let body = request_body(
            &request(vec![
                Message::System {
                    text: "be brief".to_owned(),
                },
                Message::User {
                    text: "compare them".to_owned(),
                },
                Message::Model {
                    text: "Reading both.".to_owned(),
                    calls: vec![read_call("call_1", "a.rs"), read_call("call_2", "b.rs")],
                    kept: None,
                },
                Message::Tool {
                    call_id: "call_1".to_owned(),
                    result: ToolResult::Ok { output: json!("one") },
                },
                Message::Tool {
                    call_id: "call_2".to_owned(),
                    result: ToolResult::Ok { output: json!("two") },
                },
            ]),
            StreamUsage::Include,
        );

        assert_eq!(
            body,
            json!({
                "model": "gpt-5",
                "messages": [
                    { "role": "system", "content": "be brief" },
                    { "role": "user", "content": "compare them" },
                    { "role": "assistant", "content": "Reading both.", "tool_calls": [
                        { "id": "call_1", "type": "function", "function": { "name": "read", "arguments": "{\"path\":\"a.rs\"}" } },
                        { "id": "call_2", "type": "function", "function": { "name": "read", "arguments": "{\"path\":\"b.rs\"}" } },
                    ] },
                    { "role": "tool", "tool_call_id": "call_1", "content": "one" },
                    { "role": "tool", "tool_call_id": "call_2", "content": "two" },
                ],
                "stream": true,
                "stream_options": { "include_usage": true },
            })
        );
    }

    #[test]
    fn a_reply_that_only_called_tools_has_null_content() {
        let body = request_body(
            &request(vec![Message::Model {
                text: String::new(),
                calls: vec![read_call("call_1", "a.rs")],
                kept: None,
            }]),
            StreamUsage::Include,
        );

        assert_eq!(body["messages"][0]["content"], Value::Null);
    }

    #[test]
    fn a_reply_without_calls_leaves_the_list_out() {
        let body = request_body(
            &request(vec![Message::Model {
                text: "Done.".to_owned(),
                calls: Vec::new(),
                kept: None,
            }]),
            StreamUsage::Include,
        );

        assert_eq!(body["messages"][0], json!({ "role": "assistant", "content": "Done." }));
    }

    #[test]
    fn output_that_is_not_text_is_sent_as_json() {
        let message = result(ToolResult::Ok {
            output: json!({ "lines": 3 }),
        });

        assert_eq!(message["content"], json!("{\"lines\":3}"));
    }

    #[test]
    fn a_tool_that_printed_nothing_says_so() {
        let message = result(ToolResult::Ok { output: json!("") });

        assert_eq!(message["content"], json!("(no output)"));
    }

    #[test]
    fn a_failed_call_tells_the_model_why() {
        let message = result(ToolResult::Error {
            message: "a.rs does not exist".to_owned(),
        });

        assert_eq!(
            message,
            json!({ "role": "tool", "tool_call_id": "call_1", "content": "error: a.rs does not exist" })
        );
    }

    #[test]
    fn tools_are_listed_as_functions() {
        let mut request = request(Vec::new());
        request.tools.push(ToolSpec {
            name: "read".to_owned(),
            description: "Read a file.".to_owned(),
            input_schema: json!({ "type": "object" }),
        });

        assert_eq!(
            request_body(&request, StreamUsage::Include)["tools"],
            json!([{ "type": "function", "function": {
                "name": "read",
                "description": "Read a file.",
                "parameters": { "type": "object" },
            } }])
        );
    }

    #[test]
    fn omitting_stream_usage_leaves_stream_options_out() {
        let body = request_body(&request(Vec::new()), StreamUsage::Omit);
        assert!(body.get("stream_options").is_none());
    }

    #[test]
    fn every_server_hears_the_effort_in_its_own_words() {
        let asked = |provider: &str, effort| {
            let mut request = request(Vec::new());
            request.model.provider = provider.to_owned();
            request.effort = effort;
            request.limits.thinks = Thinks {
                levels: vec![Effort::Low, Effort::High],
                can_stop: true,
                budget: false,
            };
            request_body(&request, StreamUsage::Omit)
        };
        assert_eq!(asked("mistral", Effort::Medium)["reasoning_effort"], "high");
        assert_eq!(
            asked("openrouter", Effort::Low)["reasoning"],
            json!({ "effort": "low" })
        );
        let deepseek = asked("deepseek", Effort::Medium);
        assert_eq!(deepseek["thinking"], json!({ "type": "enabled" }));
        assert_eq!(deepseek["reasoning_effort"], "high");
        assert_eq!(
            asked("deepseek", Effort::Off)["thinking"],
            json!({ "type": "disabled" })
        );
        let unknown = request_body(&request(Vec::new()), StreamUsage::Omit);
        assert!(unknown.get("reasoning_effort").is_none());
    }

    #[test]
    fn an_image_joins_the_message_before_it() {
        let image = Message::Image(Arc::new(Image {
            media_type: ImageType::Jpeg,
            data: "/9j/".to_owned(),
        }));
        let text = Message::User {
            text: "compare".to_owned(),
        };
        let body = request_body(&request(vec![text, image.clone(), image]), StreamUsage::Omit);
        let part = json!({ "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/" } });
        assert_eq!(
            body["messages"],
            json!([{ "role": "user", "content": [{ "type": "text", "text": "compare" }, part, part] }])
        );
    }
}
