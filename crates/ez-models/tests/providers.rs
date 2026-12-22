//! Tests for Anthropic, Gemini, Responses, Bedrock, Mistral, and the model catalog.

use ez_models::ReplyDecoder;
use ez_models::anthropic::{AnthropicDecoder, anthropic_body};
use ez_models::bedrock::BedrockDecoder;
use ez_models::catalog::{Catalog, CostLedger, ModelSetKind, switch_model};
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
        effort: ez_models::Effort::Medium,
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
fn catalog_model_sets_switch_notice_and_cost_ledger_match_rules() {
    let catalog = Catalog::builtin();
    let sonnet = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let entry = catalog.get(&sonnet);
    assert_eq!(entry.and_then(|e| e.input_per_million), Some(2.0));
    assert_eq!(entry.and_then(|e| e.output_per_million), Some(10.0));
    assert_eq!(entry.map(|e| e.context_window), Some(1_000_000));

    let qwen = ModelId {
        provider: "openrouter".to_owned(),
        id: "qwen3-coder".to_owned(),
    };
    assert_eq!(catalog.get(&qwen).and_then(|e| e.input_per_million), None);

    let sets = Catalog::default_sets();
    assert!(!sets.iter().any(|s| s.label.to_lowercase().contains("free")));
    assert!(sets.iter().any(|s| s.kind == ModelSetKind::Best));
    assert!(sets.iter().any(|s| s.kind == ModelSetKind::FastAndCheap));
    assert!(sets.iter().any(|s| s.kind == ModelSetKind::LocalOnly));

    let notice = switch_model(&sonnet, &qwen, 50_000);
    assert!(notice.cache_reset);
    assert!(notice.message.contains("50000"));

    let mut ledger = CostLedger::default();
    ledger.record(
        &sonnet,
        TokenUsage {
            input_tokens: 1_000_000,
            output_tokens: 100_000,
            cache_read_tokens: 500_000,
        },
        &catalog,
    );
    assert!((ledger.total_usd - 3.10).abs() < 1e-6);
    assert!((ledger.cache_hit_percent() - (500_000.0 / 1_500_000.0) * 100.0).abs() < 1e-3);
}
