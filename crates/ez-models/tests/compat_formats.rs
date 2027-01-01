//! Responses, Gemini, Anthropic and Bedrock compatibility fixtures.

use std::path::Path;
use std::sync::Arc;

use ez_models::anthropic::{AnthropicDecoder, anthropic_body};
use ez_models::bedrock::BedrockDecoder;
use ez_models::bedrock::bedrock_body;
use ez_models::compat::Compat;
use ez_models::gemini::{GeminiDecoder, gemini_body};
use ez_models::openai_chat::ChatDecoder;
use ez_models::openai_responses::{ResponsesDecoder, responses_body};
use ez_models::{Limits, Message, ReplyDecoder, Request, ToolSpec};
use ez_protocol::{Effort, Event, Image, ImageType, ModelId, Thinks};
use serde_json::{Value, json};

fn request(provider: &str, id: &str, messages: Vec<Message>, effort: Effort) -> Request {
    Request {
        session_id: "s".to_owned(),
        message_id: "m".to_owned(),
        model: ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        },
        messages,
        tools: Vec::new(),
        effort,
        limits: Limits::default(),
    }
}

fn user() -> Vec<Message> {
    vec![Message::User { text: "hi".to_owned() }]
}

fn body(provider: &str, request: &Request) -> serde_json::Value {
    Compat::for_chat(provider, "").chat_body(request)
}

fn thinking_request(provider: &str, id: &str, effort: Effort, levels: &[Effort], can_stop: bool) -> Request {
    let mut request = request(provider, id, user(), effort);
    request.limits.thinks = Thinks {
        levels: levels.to_vec(),
        can_stop,
        budget: false,
    };
    request
}

fn drain(decoder: &mut impl ReplyDecoder) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(event) = decoder.next_event() {
        events.push(event);
    }
    events
}

fn recorded(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/streams").join(name);
    std::fs::read(path).unwrap_or_default()
}

fn done(usage: (u64, u64), truncated: bool) -> Event {
    Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        usage: ez_protocol::TokenUsage {
            input_tokens: usage.0,
            output_tokens: usage.1,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
        truncated,
        model: None,
    }
}

#[test]
fn responses_body_joins_images_sets_max_output_and_guards_off() {
    let messages = vec![
        Message::User {
            text: "what is this?".to_owned(),
        },
        Message::Image(Arc::new(Image {
            media_type: ImageType::Png,
            data: "iVBO".to_owned(),
        })),
    ];
    let mut sent = request("openai", "gpt-new", messages, Effort::Off);
    sent.limits.max_output = Some(2048);
    sent.limits.thinks = Thinks {
        levels: vec![Effort::Low, Effort::High],
        can_stop: true,
        budget: false,
    };
    let body = responses_body(&sent);
    assert_eq!(body["max_output_tokens"], 2048);
    assert_eq!(body["reasoning"]["effort"], "none");
    assert_eq!(
        body["input"],
        json!([{ "role": "user", "content": [
            { "type": "input_text", "text": "what is this?" },
            { "type": "input_image", "image_url": "data:image/png;base64,iVBO" },
        ] }])
    );
    let mut mandatory = request("openai", "claude-sonnet-4-6", user(), Effort::Off);
    mandatory.limits.thinks = sent.limits.thinks.clone();
    assert!(responses_body(&mandatory).get("reasoning").is_none());
}

#[test]
fn responses_decoder_handles_reasoning_text_and_completed_output() {
    let mut decoder = ResponsesDecoder::new("openai", "s-1", "m-1");
    decoder.for_model(ModelId {
        provider: "openai".to_owned(),
        id: "gpt-5".to_owned(),
    });
    decoder.push(&recorded("responses_reasoning_text.sse"));
    decoder.finish();
    let events = drain(&mut decoder);
    assert_eq!(events.len(), 6, "{events:?}");
    assert!(matches!(&events[0], Event::ThinkingDelta { text, .. } if text == "Check "));
    assert!(matches!(&events[1], Event::ThinkingDelta { text, .. } if text == "it."));
    assert!(matches!(&events[2], Event::MessageDelta { text, .. } if text == "Done."));
    assert!(
        matches!(&events[3], Event::ToolCall { call_id, name, input, .. } if call_id == "call_1" && name == "read" && input["path"] == "a.rs")
    );
    let kept = events
        .iter()
        .find_map(|event| match event {
            Event::ReplyKept { reply, .. } => Some(reply.clone()),
            _ => None,
        })
        .unwrap_or(Value::Null);
    assert_eq!(kept.as_array().map(Vec::len), Some(3));
    assert_eq!(events[5], done((10, 5), false));

    let mut decoder = ResponsesDecoder::new("openai", "s-1", "m-1");
    decoder.for_model(ModelId {
        provider: "openai".to_owned(),
        id: "gpt-5".to_owned(),
    });
    decoder.push(&recorded("responses_completed_only.sse"));
    decoder.finish();
    let events = drain(&mut decoder);
    assert!(matches!(&events[0], Event::ThinkingDelta { text, .. } if text == "Think"));
    assert!(matches!(&events[1], Event::MessageDelta { text, .. } if text == "Answer."));
    assert!(matches!(&events[2], Event::ToolCall { call_id, name, .. } if call_id == "call_2" && name == "search"));
    assert!(matches!(&events[3], Event::ReplyKept { reply, .. } if reply.as_array().map(Vec::len) == Some(3)));
    assert_eq!(events[4], done((20, 7), false));

    let sse = concat!(
        "event: response.output_text.delta\ndata: {\"delta\":\"Hi\"}\n\n",
        "event: response.output_item.added\ndata: {\"item\":{\"id\":\"fc_1\",\"call_id\":\"c1\",\"type\":\"function_call\",\"name\":\"read\"}}\n\n",
        "event: response.function_call_arguments.delta\ndata: {\"item_id\":\"fc_1\",\"delta\":\"{\\\"path\\\":\\\"a\\\"}\"}\n\n",
        "event: response.output_item.done\ndata: {\"item\":{\"id\":\"fc_1\",\"call_id\":\"c1\",\"type\":\"function_call\",\"name\":\"read\",\"arguments\":\"{\\\"path\\\":\\\"a\\\"}\"}}\n\n",
        "event: response.completed\ndata: {\"response\":{\"output\":[{\"id\":\"fc_1\",\"call_id\":\"c1\",\"type\":\"function_call\",\"name\":\"read\",\"arguments\":\"{\\\"path\\\":\\\"a\\\"}\"},{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"Hi\"}]}]}}\n\n",
    );
    let mut decoder = ResponsesDecoder::new("openai", "s-1", "m-1");
    decoder.push(sse.as_bytes());
    decoder.finish();
    let events = drain(&mut decoder);
    let texts = events
        .iter()
        .filter(|e| matches!(e, Event::MessageDelta { .. }))
        .count();
    let calls: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::ToolCall { call_id, input, .. } => Some((call_id.as_str(), input.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(texts, 1);
    assert_eq!(calls, [("c1", json!({ "path": "a" }))]);

    let unencrypted = "event: response.completed\ndata: {\"response\":{\"output\":[{\"id\":\"rs_1\",\"type\":\"reasoning\",\"summary\":[],\"encrypted_content\":\"\"},{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"Done.\"}]}]}}\n\n";
    let mut decoder = ResponsesDecoder::new("openai", "s-1", "m-1");
    decoder.for_model(ModelId {
        provider: "openai".to_owned(),
        id: "gpt-5".to_owned(),
    });
    decoder.push(unencrypted.as_bytes());
    decoder.finish();
    let events = drain(&mut decoder);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::MessageDelta { text, .. } if text == "Done."))
    );
    assert!(!events.iter().any(|event| matches!(event, Event::ReplyKept { .. })));
}

#[test]
fn gemini_body_limits_and_decoder_errors_are_clear() {
    let mut request = thinking_request(
        "google",
        "gemini-3",
        Effort::Medium,
        &[Effort::Low, Effort::Medium, Effort::High],
        true,
    );
    request.limits.max_output = Some(4096);
    let body = gemini_body(&request);
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 4096);
    assert_eq!(body["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MEDIUM");
    for reason in [
        "SAFETY",
        "RECITATION",
        "BLOCKLIST",
        "PROHIBITED_CONTENT",
        "SPII",
        "OTHER",
    ] {
        let mut decoder = GeminiDecoder::new("google", "s", "m");
        let chunk = format!(
            "data: {{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":\"x\"}}]}},\"finishReason\":\"{reason}\"}}]}}\n\n"
        );
        decoder.push(chunk.as_bytes());
        decoder.finish();
        let events = drain(&mut decoder);
        assert!(
            matches!(
                events.last(),
                Some(Event::SessionError { message, retryable: false, .. }) if message.contains(reason)
            ),
            "{reason}: {events:?}"
        );
    }
    let mut truncated = GeminiDecoder::new("google", "s", "m");
    truncated.push(
        b"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"x\"}]},\"finishReason\":\"MAX_TOKENS\"}]}\n\n",
    );
    truncated.finish();
    assert!(matches!(
        drain(&mut truncated).last(),
        Some(Event::MessageDone { truncated: true, .. })
    ));
    let mut empty = GeminiDecoder::new("google", "s", "m");
    empty.finish();
    assert!(matches!(
        drain(&mut empty).last(),
        Some(Event::SessionError { message, retryable: true, .. }) if message.contains("ended the stream")
    ));
    let mut blank = GeminiDecoder::new("google", "s", "m");
    blank.push(b"data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\n\n");
    blank.finish();
    assert!(matches!(
        drain(&mut blank).last(),
        Some(Event::SessionError { message, retryable: true, .. }) if message.contains("empty reply")
    ));
    let mut failed = GeminiDecoder::new("google", "s", "m");
    failed.push(b"data: {\"error\":{\"code\":400,\"message\":\"bad key\"}}\n\n");
    failed.finish();
    assert!(matches!(
        drain(&mut failed).last(),
        Some(Event::SessionError { message, retryable: false, .. }) if message.contains("bad key")
    ));
}

#[test]
fn anthropic_and_bedrock_limits_and_thinking_guard() {
    let mut claude = request("anthropic", "claude-sonnet-4-6", user(), Effort::Off);
    claude.limits.thinks = Thinks {
        levels: vec![Effort::Low, Effort::High],
        can_stop: true,
        budget: false,
    };
    claude.limits.max_output = Some(1234);
    let body = anthropic_body(&claude);
    assert_eq!(body["max_tokens"], 1234);
    assert!(body.get("thinking").is_none());
    claude.limits.context_window = Some(1000);
    assert_eq!(anthropic_body(&claude)["max_tokens"], 999);
    let mut legacy = request("anthropic", "claude-opus-4-5", user(), Effort::Off);
    legacy.limits.thinks = claude.limits.thinks.clone();
    assert_eq!(anthropic_body(&legacy)["thinking"], json!({ "type": "disabled" }));
    let fallback = request("anthropic", "claude-sonnet-5-5", user(), Effort::Medium);
    assert_eq!(anthropic_body(&fallback)["max_tokens"], 32_000);
    let kimi = request("anthropic", "kimi-k2", user(), Effort::Off);
    let mut kimi = kimi;
    kimi.limits.thinks = claude.limits.thinks.clone();
    assert!(anthropic_body(&kimi).get("thinking").is_none());

    let mut bedrock = request("bedrock", "eu.anthropic.claude-sonnet-4-6", user(), Effort::Off);
    bedrock.limits.thinks = claude.limits.thinks.clone();
    bedrock.limits.max_output = Some(4321);
    let body = bedrock_body(&bedrock);
    assert_eq!(body["inferenceConfig"]["maxTokens"], 4321);
    assert!(body.get("additionalModelRequestFields").is_none());
    let mut legacy_bedrock = request("bedrock", "eu.anthropic.claude-opus-4-5", user(), Effort::Off);
    legacy_bedrock.limits.thinks = claude.limits.thinks.clone();
    assert_eq!(
        bedrock_body(&legacy_bedrock)["additionalModelRequestFields"]["thinking"],
        json!({ "type": "disabled" })
    );
}

#[test]
fn chat_decoder_and_tool_ids_fixtures_cover_basic_requests() {
    let tools = vec![ToolSpec {
        name: "read".to_owned(),
        description: "Read a file.".to_owned(),
        input_schema: json!({ "type": "object" }),
    }];
    let mut request = request("openai", "gpt-5", user(), Effort::Medium);
    request.tools = tools;
    let sent = body("openai", &request);
    assert_eq!(sent["tools"][0]["function"]["name"], "read");
    let mut decoder = ChatDecoder::new("openai", "s", "m");
    decoder.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"content_filter\"}]}\n\n");
    decoder.finish();
    assert!(matches!(
        drain(&mut decoder).last(),
        Some(Event::SessionError { message, retryable: false, .. }) if message.contains("content_filter")
    ));
}

#[test]
fn decoder_errors_are_clear_for_every_format() {
    let mut responses = ResponsesDecoder::new("openai", "s-1", "m-1");
    responses.push(b"event: response.failed\ndata: {\"response\":{\"error\":{\"message\":\"quota gone\"}}}\n\n");
    responses.finish();
    assert!(matches!(
        drain(&mut responses).last(),
        Some(Event::SessionError { message, retryable: true, .. }) if message.contains("quota gone")
    ));
    let mut anthropic = AnthropicDecoder::new("anthropic", "s-1", "m-1");
    anthropic.push(b"event: error\ndata: {\"type\":\"error\",\"error\":{\"message\":\"overloaded\"}}\n\n");
    anthropic.finish();
    assert!(matches!(
        drain(&mut anthropic).last(),
        Some(Event::SessionError { message, retryable: true, .. }) if message.contains("overloaded")
    ));
    let mut bedrock = BedrockDecoder::new("s-1", "m-1");
    bedrock.push(&[0xff; 20]);
    bedrock.finish();
    assert!(matches!(
        drain(&mut bedrock).last(),
        Some(Event::SessionError { message, .. }) if message.contains("malformed event-stream frame")
    ));
    let mut chat = ChatDecoder::new("openai", "s-1", "m-1");
    chat.push(b"data: not json\n\n");
    chat.finish();
    assert!(matches!(
        drain(&mut chat).last(),
        Some(Event::SessionError { message, retryable: true, .. }) if message.contains("not JSON")
    ));
}
