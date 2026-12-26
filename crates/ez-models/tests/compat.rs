//! Provider compatibility fixtures: request shapes, reasoning replay, limits and decoder errors.

use ez_models::compat::{Compat, MaxTokensField, ToolIdStyle, anthropic_requires_thinking, standard_tool_id};
use ez_models::openai_chat::ChatDecoder;
use ez_models::{Effort, KeptReply, Limits, Message, ReplyDecoder, Request, Thinks, ToolCall};
use ez_protocol::{Event, ModelId, ToolResult};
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

fn thinking_request(provider: &str, id: &str, effort: Effort, levels: &[Effort], can_stop: bool) -> Request {
    let mut request = request(provider, id, user(), effort);
    request.limits.thinks = Thinks {
        levels: levels.to_vec(),
        can_stop,
        budget: false,
    };
    request
}

fn body(provider: &str, request: &Request) -> Value {
    Compat::for_chat(provider, "").chat_body(request)
}

fn drain(decoder: &mut impl ReplyDecoder) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(event) = decoder.next_event() {
        events.push(event);
    }
    events
}

#[test]
fn chat_thinking_effort_maps_to_each_providers_wire() {
    let levels = [Effort::Low, Effort::High];
    let openai = thinking_request("openai", "gpt-5", Effort::Medium, &levels, true);
    let sent = body("openai", &openai);
    assert_eq!(sent["reasoning_effort"], "high");
    assert_eq!(sent["stream_options"]["include_usage"], true);
    let off = thinking_request("openai", "gpt-5.1", Effort::Off, &levels, true);
    assert_eq!(body("openai", &off)["reasoning_effort"], "none");
    let generic = thinking_request("custom", "model-x", Effort::Off, &levels, true);
    assert!(body("custom", &generic).get("reasoning_effort").is_none());

    let router = thinking_request("openrouter", "qwen/qwen3", Effort::Low, &levels, true);
    assert_eq!(body("openrouter", &router)["reasoning"], json!({ "effort": "low" }));
    let mandatory = thinking_request("openrouter", "anthropic/claude-sonnet-4-6", Effort::Off, &levels, true);
    assert!(body("openrouter", &mandatory).get("reasoning").is_none());
    let optional = thinking_request("openrouter", "anthropic/claude-sonnet-4-5", Effort::Off, &levels, true);
    assert_eq!(body("openrouter", &optional)["reasoning"]["effort"], "none");

    let deepseek = thinking_request("deepseek", "deepseek-v4-pro", Effort::Medium, &levels, true);
    let sent = body("deepseek", &deepseek);
    assert_eq!(sent["thinking"], json!({ "type": "enabled" }));
    assert_eq!(sent["reasoning_effort"], "high");
    let off = thinking_request("deepseek", "deepseek-v4-pro", Effort::Off, &levels, true);
    let sent = body("deepseek", &off);
    assert_eq!(sent["thinking"], json!({ "type": "disabled" }));
    assert!(sent.get("reasoning_effort").is_none());

    let zai = thinking_request("zai", "glm-5.2", Effort::High, &[Effort::High, Effort::Max], true);
    let sent = body("zai", &zai);
    assert_eq!(sent["thinking"], json!({ "type": "enabled", "clear_thinking": false }));
    assert_eq!(sent["reasoning_effort"], "high");
    let zai_off = thinking_request("zai", "glm-5.2", Effort::Off, &[Effort::High, Effort::Max], true);
    assert_eq!(body("zai", &zai_off)["thinking"], json!({ "type": "disabled" }));
    let zai_forced = thinking_request("zai", "glm-5.3", Effort::Off, &[Effort::Low, Effort::High], true);
    let sent = body("zai", &zai_forced);
    assert_eq!(sent["reasoning_effort"], "low");
    assert_eq!(sent["thinking"]["type"], "enabled");

    let upsidedown = thinking_request("moonshotai", "kimi-k3", Effort::High, &levels, true);
    let sent = body("moonshotai", &upsidedown);
    assert_eq!(sent["reasoning_effort"], "high");
    assert!(sent.get("thinking").is_none());
    let moonshot_off = thinking_request("moonshotai", "kimi-k2.6", Effort::Off, &levels, true);
    let sent = body("moonshotai", &moonshot_off);
    assert_eq!(sent["thinking"], json!({ "type": "disabled" }));
    assert!(sent.get("reasoning_effort").is_none());
    let mut toggle_only = thinking_request("moonshotai", "kimi-k2.6", Effort::Medium, &[], false);
    toggle_only.limits.thinks.budget = true;
    assert_eq!(
        body("moonshotai", &toggle_only)["thinking"],
        json!({ "type": "enabled", "keep": "all" })
    );

    let qwen = thinking_request("alibaba", "qwen3.7-plus", Effort::High, &levels, true);
    let sent = body("alibaba", &qwen);
    assert_eq!(sent["enable_thinking"], true);
    assert_eq!(sent["reasoning_effort"], "high");
    assert_eq!(sent["preserve_thinking"], true);
    let qwen_off = thinking_request("alibaba", "qwen3.7-plus", Effort::Off, &levels, true);
    let sent = body("alibaba", &qwen_off);
    assert_eq!(sent["enable_thinking"], false);
    assert!(sent.get("reasoning_effort").is_none());

    let together = thinking_request("togetherai", "m", Effort::Medium, &levels, true);
    let sent = body("togetherai", &together);
    assert_eq!(sent["reasoning"], json!({ "enabled": true }));
    assert!(sent.get("reasoning_effort").is_none());
    let together_off = thinking_request("togetherai", "m", Effort::Off, &levels, true);
    assert_eq!(
        body("togetherai", &together_off)["reasoning"],
        json!({ "enabled": false })
    );

    let workers = thinking_request("cloudflare-workers-ai", "m", Effort::Medium, &levels, true);
    let sent = body("cloudflare-workers-ai", &workers);
    assert_eq!(
        sent["chat_template_kwargs"],
        json!({ "enable_thinking": true, "thinking": true })
    );
    assert!(sent.get("reasoning_effort").is_none());
    for provider in ["cloudflare-ai-gateway", "nvidia", "cerebras", "xai"] {
        let sent = body(
            provider,
            &thinking_request(provider, "m", Effort::Medium, &levels, true),
        );
        assert!(sent.get("reasoning_effort").is_none(), "{provider}: {sent}");
        assert!(sent.get("reasoning").is_none(), "{provider}: {sent}");
    }
}

#[test]
fn chat_output_fields_roles_and_stream_usage_follow_the_provider() {
    let providers = [
        ("openai", "gpt-5", "max_completion_tokens"),
        ("deepseek", "deepseek-v4-pro", "max_tokens"),
        ("zai", "glm-5.2", "max_tokens"),
        ("moonshotai", "kimi-k3", "max_tokens"),
        ("togetherai", "m", "max_tokens"),
        ("nvidia", "m", "max_tokens"),
        ("cloudflare-ai-gateway", "m", "max_tokens"),
        ("cerebras", "m", "max_completion_tokens"),
        ("xai", "grok-4", "max_completion_tokens"),
        ("mistral", "mistral-large-latest", "max_tokens"),
        ("custom", "m", "max_completion_tokens"),
    ];
    for (provider, id, field) in providers {
        let mut request = request(provider, id, user(), Effort::Medium);
        request.limits.max_output = Some(2048);
        let sent = body(provider, &request);
        assert_eq!(sent[field], 2048, "{provider}");
        let other = if field == "max_tokens" {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        assert!(sent.get(other).is_none(), "{provider}: {sent}");
    }
    let mut mistral = request("mistral", "mistral-large-latest", user(), Effort::Medium);
    mistral.limits.max_output = Some(1000);
    assert!(body("mistral", &mistral).get("stream_options").is_none());
    let mut gemini_chat = request("gemini", "gemini-3", user(), Effort::Medium);
    gemini_chat.limits.max_output = Some(1000);
    assert!(body("gemini", &gemini_chat).get("stream_options").is_none());

    let system = vec![
        Message::System {
            text: "be brief".to_owned(),
        },
        Message::User { text: "hi".to_owned() },
    ];
    let openai = body("openai", &request("openai", "gpt-5", system.clone(), Effort::Medium));
    assert_eq!(openai["messages"][0]["role"], "developer");
    let plain = body("openai", &request("openai", "gpt-4o", system.clone(), Effort::Medium));
    assert_eq!(plain["messages"][0]["role"], "system");
    let other = body("custom", &request("custom", "gpt-5", system, Effort::Medium));
    assert_eq!(other["messages"][0]["role"], "system");

    assert_eq!(
        Compat::for_chat("custom", "https://api.z.ai/api/paas/v4").thinking,
        ez_models::ThinkingFormat::Zai
    );
    assert_eq!(
        Compat::for_chat("custom", "https://api.mistral.ai/v1").tool_ids,
        ToolIdStyle::Mistral
    );
    assert_eq!(
        Compat::for_chat("openai", "").max_tokens_field,
        MaxTokensField::MaxCompletionTokens
    );
    assert!(anthropic_requires_thinking("claude-sonnet-4-6"));
    assert!(!anthropic_requires_thinking("claude-old"));
    assert_eq!(standard_tool_id("call_1|item_2"), "call_1_item_2");
}

#[test]
fn tool_ids_and_mistral_wire_are_normalized_consistently() {
    let long = format!("call_{}|item_{}", "a".repeat(50), "b".repeat(50));
    let call = |id: &str| ToolCall {
        call_id: id.to_owned(),
        name: "read".to_owned(),
        input: json!({ "path": "a.rs" }),
    };
    let result = |id: &str| Message::Tool {
        call_id: id.to_owned(),
        result: ToolResult::Ok { output: json!("ok") },
    };
    let messages = vec![
        Message::User { text: "go".to_owned() },
        Message::Model {
            text: String::new(),
            calls: vec![call(&long), call("call_a|item_1")],
            kept: None,
        },
        result(&long),
        result("call_a|item_1"),
    ];
    let chat = request("openai", "gpt-5", messages.clone(), Effort::Medium);
    let sent = body("openai", &chat);
    let first = sent["messages"][1]["tool_calls"][0]["id"].as_str().unwrap_or_default();
    let tool = sent["messages"][2]["tool_call_id"].as_str().unwrap_or_default();
    assert!(first.len() <= 40);
    assert_eq!(first, tool);
    assert_eq!(sent["messages"][1]["tool_calls"][1]["id"], "call_a_item_1");
    assert_eq!(sent["messages"][3]["tool_call_id"], "call_a_item_1");

    let mut mistral = request("mistral", "mistral-large-latest", messages, Effort::Medium);
    mistral.limits.thinks = Thinks {
        levels: vec![Effort::Low, Effort::High],
        can_stop: false,
        budget: false,
    };
    mistral.limits.max_output = Some(512);
    let sent = Compat::for_chat("mistral", "https://api.mistral.ai/v1").chat_body(&mistral);
    assert_eq!(sent["max_tokens"], 512);
    assert_eq!(sent["reasoning_effort"], "high");
    assert!(sent.get("stream_options").is_none());
    let ids = [
        sent["messages"][1]["tool_calls"][0]["id"].as_str().unwrap_or_default(),
        sent["messages"][1]["tool_calls"][1]["id"].as_str().unwrap_or_default(),
    ];
    assert!(
        ids.iter()
            .all(|id| id.len() == 9 && id.chars().all(|ch| ch.is_ascii_alphanumeric()))
    );
    assert_eq!(sent["messages"][2]["tool_call_id"], ids[0]);
    assert_eq!(sent["messages"][3]["tool_call_id"], ids[1]);
}

#[test]
fn opencode_go_reasoning_is_read_once_and_replayed_as_reasoning_content() {
    let mut decoder = ChatDecoder::new("opencode-go", "s-1", "m-1");
    decoder.for_model(ModelId {
        provider: "opencode-go".to_owned(),
        id: "m".to_owned(),
    });
    decoder.push(
        concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning\":\"Check \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"it.\",\"reasoning\":\"it.\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Done.\"}}]}\n\n",
            "data: [DONE]\n\n",
        )
        .as_bytes(),
    );
    decoder.finish();
    let events = drain(&mut decoder);
    let kept = events.iter().find_map(|event| match event {
        Event::ReplyKept { reply, .. } => Some(reply.clone()),
        _ => None,
    });
    assert_eq!(
        kept.as_ref().map(|k| k["reasoning_content"].clone()),
        Some(json!("Check it."))
    );
    assert!(kept.as_ref().and_then(|k| k.get("reasoning")).is_none());
    let thinking: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::ThinkingDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(thinking, ["Check ", "it."]);

    let model = ModelId {
        provider: "opencode-go".to_owned(),
        id: "m".to_owned(),
    };
    let replay = request(
        "opencode-go",
        "m",
        vec![Message::Model {
            text: "Done.".to_owned(),
            calls: Vec::new(),
            kept: Some(KeptReply {
                model,
                reply: kept.unwrap_or(Value::Null),
            }),
        }],
        Effort::Medium,
    );
    let sent = body("opencode-go", &replay);
    assert_eq!(sent["messages"][0]["reasoning_content"], "Check it.");
    assert!(sent["messages"][0].get("reasoning").is_none());
}

#[test]
fn mistral_typed_reasoning_streams_and_replays_as_content() {
    let mut decoder = ChatDecoder::new("mistral", "s-1", "m-1");
    decoder.for_model(ModelId {
        provider: "mistral".to_owned(),
        id: "mistral-large-latest".to_owned(),
    });
    let first = serde_json::to_string(&json!({
        "choices": [{ "delta": { "content": [
            { "type": "thinking", "thinking": [{ "type": "text", "text": "hm" }] }
        ] } }]
    }))
    .unwrap_or_default();
    let second = serde_json::to_string(&json!({
        "choices": [{ "delta": { "content": "yes" } }]
    }))
    .unwrap_or_default();
    decoder.push(format!("data: {first}\n\ndata: {second}\n\ndata: [DONE]\n\n").as_bytes());
    decoder.finish();
    let events = drain(&mut decoder);
    assert!(matches!(&events[0], Event::ThinkingDelta { text, .. } if text == "hm"));
    assert!(matches!(&events[1], Event::MessageDelta { text, .. } if text == "yes"));
    let kept = events.iter().find_map(|event| match event {
        Event::ReplyKept { reply, .. } => Some(reply.clone()),
        _ => None,
    });
    let replay = request(
        "mistral",
        "mistral-large-latest",
        vec![Message::Model {
            text: "yes".to_owned(),
            calls: Vec::new(),
            kept: Some(KeptReply {
                model: ModelId {
                    provider: "mistral".to_owned(),
                    id: "mistral-large-latest".to_owned(),
                },
                reply: kept.unwrap_or(Value::Null),
            }),
        }],
        Effort::Medium,
    );
    let sent = body("mistral", &replay);
    let whole = json!([
        { "type": "thinking", "thinking": [{ "type": "text", "text": "hm" }] },
        { "type": "text", "text": "yes" },
    ]);
    assert_eq!(sent["messages"][0]["content"], whole);
    assert!(sent["messages"][0].get("reasoning_content").is_none());
}
