//! Adapter wire fixtures: endpoints, auth headers and request bodies for every format.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ez_models::{
    AnthropicMessages, BedrockConverse, Compat, Effort, GoogleGemini, Limits, Message, MistralChat, OpenAiChat,
    OpenAiResponses, Provider, Request, Thinks,
};
use ez_protocol::{ModelId, ToolResult};
use futures_core::Stream;
use serde_json::Value;

fn response() -> &'static [u8] {
    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
}

fn head_length(head: &str) -> Option<usize> {
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    Some(head.len() + 4 + length.unwrap_or(0))
}

fn serve() -> (String, Receiver<String>) {
    let (heard, asked) = channel();
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind: {listener:?}");
    let address = listener
        .as_ref()
        .ok()
        .and_then(|listener| listener.local_addr().ok())
        .map(|address| address.to_string());
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.and_then(|listener| listener.accept()) {
            let mut data = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..at]);
                    let total = head_length(&head).unwrap_or(data.len());
                    if data.len() >= total {
                        break;
                    }
                }
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                data.extend_from_slice(&buffer[..read]);
            }
            let _ = heard.send(String::from_utf8_lossy(&data).into_owned());
            let _ = stream.write_all(response());
        }
    });
    (format!("http://{}", address.unwrap_or_default()), asked)
}

fn request(provider: &str, id: &str, messages: Vec<Message>) -> Request {
    Request {
        session_id: "s-42".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        },
        messages,
        tools: Vec::new(),
        effort: Effort::High,
        limits: Limits {
            thinks: Thinks {
                levels: vec![Effort::Low, Effort::High],
                can_stop: true,
                budget: false,
            },
            max_output: Some(1000),
            ..Limits::default()
        },
    }
}

fn capture<P: Provider>(request: Request, make: impl FnOnce(&str) -> Result<P, reqwest::Error>) -> String {
    let (base, asked) = serve();
    let built = make(&base);
    assert!(built.is_ok());
    if let Ok(built) = built {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        assert!(runtime.is_ok());
        if let Ok(runtime) = runtime {
            runtime.block_on(async {
                let mut stream = Box::pin(built.stream(request));
                while poll_fn(|cx| stream.as_mut().poll_next(cx)).await.is_some() {}
            });
        }
    }
    asked.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
}

fn split(raw: &str) -> (String, String, Value) {
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
    let lower = head.to_ascii_lowercase();
    let target = head
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or_default()
        .to_owned();
    let json = serde_json::from_str::<Value>(body).unwrap_or(Value::Null);
    (lower, target, json)
}

#[test]
fn every_chat_adapter_sends_its_wire_format() {
    let openai = capture(
        request(
            "deepseek",
            "deepseek-v4-pro",
            vec![Message::User { text: "hi".to_owned() }],
        ),
        |base| OpenAiChat::new("deepseek", format!("{base}/v1"), "key"),
    );
    let (head, target, body) = split(&openai);
    assert_eq!(target, "/v1/chat/completions");
    assert!(head.contains("authorization: bearer key"), "{head}");
    assert!(head.contains("user-agent: ezcode/"), "{head}");
    assert_eq!(body["max_tokens"], 1000);
    assert!(body.get("max_completion_tokens").is_none());
    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["reasoning_effort"], "high");
    assert_eq!(body["stream_options"]["include_usage"], true);

    let mistral = capture(
        request(
            "mistral",
            "mistral-large-latest",
            vec![
                Message::User { text: "go".to_owned() },
                Message::Model {
                    text: String::new(),
                    calls: vec![ez_models::ToolCall {
                        call_id: "call_abc-12345".to_owned(),
                        name: "read".to_owned(),
                        input: serde_json::json!({ "path": "a" }),
                    }],
                    kept: None,
                },
                Message::Tool {
                    call_id: "call_abc-12345".to_owned(),
                    result: ToolResult::Ok {
                        output: serde_json::json!("ok"),
                    },
                },
            ],
        ),
        |base| MistralChat::new(format!("{base}/v1"), "key"),
    );
    let (head, target, body) = split(&mistral);
    assert_eq!(target, "/v1/chat/completions");
    assert!(head.contains("authorization: bearer key"), "{head}");
    assert_eq!(body["max_tokens"], 1000);
    assert!(body.get("max_completion_tokens").is_none());
    assert!(body.get("stream_options").is_none(), "{body}");
    let call = body["messages"][1]["tool_calls"][0]["id"].as_str().unwrap_or_default();
    let result = body["messages"][2]["tool_call_id"].as_str().unwrap_or_default();
    assert_eq!(call.len(), 9);
    assert_eq!(call, result);
}

#[test]
fn responses_and_anthropic_adapters_send_their_wire_format() {
    let responses = capture(
        request("openai", "gpt-5", vec![Message::User { text: "hi".to_owned() }]),
        |base| OpenAiResponses::new("openai", format!("{base}/v1"), "key"),
    );
    let (head, target, body) = split(&responses);
    assert_eq!(target, "/v1/responses");
    assert!(head.contains("authorization: bearer key"), "{head}");
    assert_eq!(body["max_output_tokens"], 1000);
    assert_eq!(body["reasoning"]["effort"], "high");

    let anthropic = capture(
        request(
            "anthropic",
            "claude-sonnet-5-5",
            vec![Message::User { text: "hi".to_owned() }],
        ),
        |base| AnthropicMessages::new("anthropic", format!("{base}/v1"), "key"),
    );
    let (head, target, body) = split(&anthropic);
    assert_eq!(target, "/v1/messages");
    assert!(head.contains("x-api-key: key"), "{head}");
    assert!(head.contains("anthropic-version: 2023-06-01"), "{head}");
    assert_eq!(body["max_tokens"], 1000);
}

#[test]
fn gemini_and_bedrock_adapters_send_their_wire_format() {
    let gemini_request = || request("google", "gemini-3", vec![Message::User { text: "hi".to_owned() }]);
    for suffix in ["", "/v1beta"] {
        let raw = capture(gemini_request(), |base| {
            GoogleGemini::new("google", format!("{base}{suffix}"), "key")
        });
        let (head, target, body) = split(&raw);
        assert_eq!(target, "/v1beta/models/gemini-3:streamGenerateContent?alt=sse");
        assert!(!target.contains("/v1beta/v1beta"), "{target}");
        assert!(head.contains("x-goog-api-key: key"), "{head}");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 1000);
    }

    let bedrock = capture(
        request(
            "bedrock",
            "anthropic.claude-sonnet-4-6",
            vec![Message::User { text: "hi".to_owned() }],
        ),
        |base| BedrockConverse::new("us-east-1", "token").map(|provider| provider.with_base_url(base)),
    );
    let (head, target, body) = split(&bedrock);
    assert_eq!(target, "/model/anthropic.claude-sonnet-4-6/converse-stream");
    assert!(head.contains("authorization: bearer token"), "{head}");
    assert_eq!(body["inferenceConfig"]["maxTokens"], 1000);
    assert_eq!(body["additionalModelRequestFields"]["thinking"]["type"], "adaptive");
    assert_eq!(body["additionalModelRequestFields"]["output_config"]["effort"], "high");
}

#[test]
fn compatibility_profiles_are_public_for_every_provider_key() {
    for (provider, expected) in [
        ("deepseek", ez_models::ThinkingFormat::DeepSeek),
        ("zai", ez_models::ThinkingFormat::Zai),
        ("moonshotai", ez_models::ThinkingFormat::Moonshot),
        ("alibaba", ez_models::ThinkingFormat::Qwen),
        ("togetherai", ez_models::ThinkingFormat::Together),
        ("cloudflare-workers-ai", ez_models::ThinkingFormat::CloudflareWorkers),
        ("nvidia", ez_models::ThinkingFormat::Omit),
        ("cerebras", ez_models::ThinkingFormat::Omit),
        ("xai", ez_models::ThinkingFormat::Omit),
        ("openrouter", ez_models::ThinkingFormat::OpenRouter),
    ] {
        let compat = Compat::for_chat(provider, "");
        assert_eq!(compat.thinking, expected, "{provider}");
    }
}
