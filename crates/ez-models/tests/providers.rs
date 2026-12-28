//! Tests for Anthropic, Gemini, Responses, Bedrock, Mistral, and the model catalog.

use ez_models::ReplyDecoder;
use ez_models::anthropic::{AnthropicDecoder, anthropic_body};
use ez_models::bedrock::BedrockDecoder;
use ez_models::catalog::{Catalog, switch_model};
use ez_models::gemini::GeminiDecoder;
use ez_models::mistral::normalize_request;
use ez_models::openai_responses::ResponsesDecoder;
use ez_models::provider::{Message, Request, ToolCall, ToolSpec};
use ez_protocol::{Event, ModelId, TokenUsage, ToolResult};
use serde_json::json;

fn sample_request() -> Request {
    Request {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
        messages: vec![
            Message::System {
                text: "Be precise.".to_owned(),
            },
            Message::User {
                text: "Check status".to_owned(),
            },
            Message::Model {
                text: String::new(),
                calls: vec![ToolCall {
                    call_id: "call_long_identifier_12345".to_owned(),
                    name: "read".to_owned(),
                    input: json!({ "path": "a.rs" }),
                }],
                kept: None,
            },
            Message::Tool {
                call_id: "call_long_identifier_12345".to_owned(),
                result: ToolResult::Ok { output: json!("ok") },
            },
        ],
        tools: vec![ToolSpec {
            name: "read".to_owned(),
            description: "Read a file".to_owned(),
            input_schema: json!({ "type": "object" }),
        }],
        effort: ez_protocol::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

fn drain<F: FnMut() -> Option<Event>>(mut next: F) -> Vec<Event> {
    let mut out = Vec::new();
    while let Some(event) = next() {
        out.push(event);
    }
    out
}

#[test]
fn anthropic_decoder_streams_thinking_text_tools_and_cache_usage() {
    let body = anthropic_body(&sample_request());
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["tools"][0]["cache_control"]["type"], "ephemeral");

    let mut dec = AnthropicDecoder::new("anthropic", "s-1", "m-1");
    let sse = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":100,\"cache_read_input_tokens\":40,\"output_tokens\":0}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Plan \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Done\"}}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"tu_1\",\"name\":\"read\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"a.rs\\\"}\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":22}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    dec.push(sse.as_bytes());
    let events = drain(|| dec.next_event());
    assert!(matches!(events[0], Event::ThinkingDelta { ref text, .. } if text == "Plan "));
    assert!(matches!(events[1], Event::MessageDelta { ref text, .. } if text == "Done"));
    assert!(matches!(events[2], Event::ToolCall { ref call_id, ref name, .. } if call_id == "tu_1" && name == "read"));
    assert!(matches!(
        events[3],
        Event::MessageDone {
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 22,
                cache_read_tokens: 40,
                cache_write_tokens: 0,
            },
            truncated: false,
            ..
        }
    ));
}

#[test]
fn anthropic_drops_partial_tool_calls_when_truncated() {
    let mut dec = AnthropicDecoder::new("anthropic", "s-1", "m-1");
    let sse = concat!(
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"tu_1\",\"name\":\"edit\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"},\"usage\":{\"output_tokens\":5}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    dec.push(sse.as_bytes());
    let events = drain(|| dec.next_event());
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], Event::MessageDone { truncated: true, .. }));
}

#[test]
fn gemini_decoder_handles_thought_text_tool_and_cache_usage() {
    let mut dec = GeminiDecoder::new("google", "s-1", "m-1");
    let sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"hmm\",\"thought\":true},{\"text\":\"hi\"},{\"functionCall\":{\"name\":\"read\",\"args\":{\"path\":\"README.md\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":50,\"cachedContentTokenCount\":20,\"candidatesTokenCount\":10}}\n\n";
    dec.push(sse.as_bytes());
    dec.finish();
    let events = drain(|| dec.next_event());
    assert!(matches!(events[0], Event::ThinkingDelta { ref text, .. } if text == "hmm"));
    assert!(matches!(events[1], Event::MessageDelta { ref text, .. } if text == "hi"));
    assert!(matches!(events[2], Event::ToolCall { ref name, .. } if name == "read"));
    assert!(matches!(
        events[3],
        Event::MessageDone {
            usage: TokenUsage {
                input_tokens: 30,
                output_tokens: 10,
                cache_read_tokens: 20,
                cache_write_tokens: 0,
            },
            truncated: false,
            ..
        }
    ));
}

#[test]
fn responses_decoder_handles_deltas_tools_and_incomplete() {
    let mut dec = ResponsesDecoder::new("openai", "s-1", "m-1");
    let sse = concat!(
        "event: response.reasoning_summary_text.delta\n",
        "data: {\"delta\":\"think\"}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"delta\":\"hello\"}\n\n",
        "event: response.output_item.added\n",
        "data: {\"item\":{\"id\":\"fc_1\",\"call_id\":\"c1\",\"type\":\"function_call\",\"name\":\"git\"}}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"item_id\":\"fc_1\",\"delta\":\"{\\\"action\\\":\\\"status\\\"}\"}\n\n",
        "event: response.completed\n",
        "data: {\"response\":{\"usage\":{\"input_tokens\":80,\"output_tokens\":12,\"input_tokens_details\":{\"cached_tokens\":30}}}}\n\n",
    );
    dec.push(sse.as_bytes());
    let events = drain(|| dec.next_event());
    assert!(matches!(events[0], Event::ThinkingDelta { ref text, .. } if text == "think"));
    assert!(matches!(events[1], Event::MessageDelta { ref text, .. } if text == "hello"));
    assert!(matches!(events[2], Event::ToolCall { ref call_id, ref name, .. } if call_id == "c1" && name == "git"));
    assert!(matches!(
        events[3],
        Event::MessageDone {
            usage: TokenUsage {
                input_tokens: 50,
                output_tokens: 12,
                cache_read_tokens: 30,
                cache_write_tokens: 0,
            },
            truncated: false,
            ..
        }
    ));
}

#[test]
fn bedrock_decoder_reads_event_stream_frames() {
    let payload = br#"{"contentBlockDelta":{"contentBlockIndex":0,"delta":{"text":"hello bedrock"}}}"#;
    let total_len = (16 + payload.len()) as u32;
    let mut frame = Vec::new();
    frame.extend_from_slice(&total_len.to_be_bytes());
    frame.extend_from_slice(&0_u32.to_be_bytes());
    frame.extend_from_slice(&0_u32.to_be_bytes());
    frame.extend_from_slice(payload);
    frame.extend_from_slice(&0_u32.to_be_bytes());

    let mut dec = BedrockDecoder::new("s-1", "m-1");
    dec.push(&frame);
    dec.push_json_event(&json!({
        "metadata": { "usage": { "inputTokens": 40, "outputTokens": 6, "cacheReadInputTokens": 10 } }
    }));
    let events = drain(|| dec.next_event());
    assert!(matches!(events[0], Event::MessageDelta { ref text, .. } if text == "hello bedrock"));
    assert!(matches!(
        events[1],
        Event::MessageDone {
            usage: TokenUsage {
                input_tokens: 40,
                output_tokens: 6,
                cache_read_tokens: 10,
                cache_write_tokens: 0,
            },
            ..
        }
    ));
}

#[test]
fn mistral_normalizes_matching_model_and_tool_ids() {
    let normalized = normalize_request(sample_request());
    let model_id = match &normalized.messages[2] {
        Message::Model { calls, .. } => calls[0].call_id.clone(),
        _ => String::new(),
    };
    let tool_id = match &normalized.messages[3] {
        Message::Tool { call_id, .. } => call_id.clone(),
        _ => String::new(),
    };
    assert_eq!(model_id.len(), 9);
    assert_eq!(model_id, tool_id);
}

#[test]
fn catalog_model_sets_switch_notice_and_cost_match_rules() {
    let mut catalog = Catalog::builtin();
    assert!(
        catalog.list.entries.is_empty(),
        "the built-in catalog has providers, no models"
    );
    let listed = r#"{
        "anthropic": { "models": {
            "claude-sonnet-5-5": {
                "name": "Claude Sonnet 5.5",
                "limit": { "context": 1000000, "output": 128000 },
                "cost": { "input": 2.0, "output": 10.0, "cache_read": 0.1, "cache_write": 2.5 }
            }
        } },
        "openrouter": { "models": {
            "qwen/qwen3-coder": { "name": "Qwen3 Coder", "limit": { "context": 262144 } }
        } },
        "deepseek": { "models": {
            "deepseek-flash": { "name": "DeepSeek Flash", "limit": { "context": 1000000 } }
        } }
    }"#;
    catalog
        .list
        .merge(ez_models::parse_models_dev_json(listed).unwrap_or_default());
    let sonnet = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let entry = catalog.list.get(&sonnet);
    assert_eq!(entry.and_then(|e| e.input_per_million), Some(2.0));
    assert_eq!(entry.and_then(|e| e.output_per_million), Some(10.0));
    assert_eq!(entry.map(|e| e.context_window), Some(1_000_000));

    let qwen = ModelId {
        provider: "openrouter".to_owned(),
        id: "qwen/qwen3-coder".to_owned(),
    };
    assert_eq!(catalog.list.get(&qwen).and_then(|e| e.input_per_million), None);

    let notice = switch_model(&sonnet, &qwen, 50_000);
    assert!(notice.cache_reset);
    assert!(notice.message.contains("50000"));

    let cost = entry.and_then(|entry| {
        entry.cost_usd(TokenUsage {
            input_tokens: 1_000_000,
            output_tokens: 100_000,
            cache_read_tokens: 500_000,
            cache_write_tokens: 0,
        })
    });
    assert!(cost.is_some_and(|cost| (cost - 3.05).abs() < 1e-6));
}

#[test]
fn what_is_written_to_the_cache_is_counted_and_priced() {
    let mut dec = AnthropicDecoder::new("anthropic", "s-1", "m-1");
    let sse = concat!(
        "event: message_start\n",
        "data: {\"message\":{\"usage\":{\"input_tokens\":100,\"cache_creation_input_tokens\":900,\"cache_read_input_tokens\":5,\"output_tokens\":0}}}\n\n",
        "event: message_delta\n",
        "data: {\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":10}}\n\n",
        "event: message_stop\n",
        "data: {}\n\n",
    );
    dec.push(sse.as_bytes());
    let events = drain(|| dec.next_event());
    let usage = TokenUsage {
        input_tokens: 1_000,
        output_tokens: 10,
        cache_read_tokens: 5,
        cache_write_tokens: 900,
    };
    assert!(matches!(&events[..], [Event::MessageDone { usage: counted, .. }] if *counted == usage));
    let priced = r#"{"a":{"models":{"m":{"cost":{"input":4,"output":20,"cache_read":0.2,"cache_write":5}}}}}"#;
    let entries = ez_models::parse_models_dev_json(priced).unwrap_or_default();
    let cost = entries.first().and_then(|entry| entry.cost_usd(usage));
    let expected = (100.0 * 4.0 + 900.0 * 5.0 + 5.0 * 0.2 + 10.0 * 20.0) / 1_000_000.0;
    assert!(cost.is_some_and(|cost| (cost - expected).abs() < 1e-12), "{cost:?}");
}

#[test]
fn a_long_conversation_is_marked_for_the_cache_near_its_end() {
    let mut request = sample_request();
    for at in 0..3 {
        request.messages.push(Message::User {
            text: format!("note {at}"),
        });
        request.messages.push(Message::Model {
            text: "ok".to_owned(),
            calls: Vec::new(),
            kept: None,
        });
    }
    let body = anthropic_body(&request);
    let marks = body.to_string().matches("cache_control").count();
    assert_eq!(marks, 4, "tools, system and two turns: the most Claude allows");
    let turns = body["messages"].as_array().cloned().unwrap_or_default();
    let marked: Vec<&str> = turns
        .iter()
        .flat_map(|turn| turn["content"].as_array().into_iter().flatten())
        .filter(|block| block.get("cache_control").is_some())
        .filter_map(|block| block["text"].as_str())
        .collect();
    assert_eq!(marked, ["note 1", "note 2"]);
    request.model.id = "anthropic.claude-x".to_owned();
    let bedrock = ez_models::bedrock::bedrock_body(&request).to_string();
    assert_eq!(bedrock.matches("cachePoint").count(), 4);
    request.model.id = "amazon.nova".to_owned();
    assert!(
        !ez_models::bedrock::bedrock_body(&request)
            .to_string()
            .contains("cachePoint")
    );
}
