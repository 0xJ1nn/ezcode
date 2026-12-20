use std::path::Path;

use ez_models::openai_chat::ChatDecoder;
use ez_protocol::{Event, TokenUsage};
use serde_json::json;

fn decoder() -> ChatDecoder {
    ChatDecoder::new("openai", "s-1", "m-1")
}

fn recorded(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/streams").join(name);
    let bytes = std::fs::read(&path);
    assert!(
        bytes.is_ok(),
        "cannot read {}: {:?}",
        path.display(),
        bytes.as_ref().err()
    );
    bytes.unwrap_or_default()
}

fn collect(decoder: &mut ChatDecoder) -> Vec<Event> {
    let mut events = Vec::new();
    while let Some(event) = decoder.next_event() {
        events.push(event);
    }
    events
}

fn replay(name: &str) -> Vec<Event> {
    let mut decoder = decoder();
    decoder.push(&recorded(name));
    decoder.finish();
    collect(&mut decoder)
}

fn delta(text: &str) -> Event {
    Event::MessageDelta {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: text.to_owned(),
    }
}

fn done(input_tokens: u64, output_tokens: u64, cache_read_tokens: u64) -> Event {
    Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        usage: TokenUsage {
            input_tokens,
            output_tokens,
            cache_read_tokens,
        },
        truncated: false,
    }
}

#[test]
fn text_streams_every_delta_then_the_usage() {
    assert_eq!(
        replay("text.sse"),
        vec![delta("The file"), delta(" is short."), done(56, 9, 64)]
    );
}

#[test]
fn a_reply_read_one_byte_at_a_time_decodes_the_same() {
    let mut decoder = decoder();
    for byte in recorded("text.sse") {
        decoder.push(&[byte]);
    }
    decoder.finish();

    assert_eq!(collect(&mut decoder), replay("text.sse"));
}

#[test]
fn a_tool_call_joins_arguments_split_across_chunks() {
    assert_eq!(
        replay("tool_call.sse"),
        vec![
            Event::ToolCall {
                session_id: "s-1".to_owned(),
                call_id: "call_1".to_owned(),
                name: "read".to_owned(),
                input: json!({ "path": "crates/ez-models/src/lib.rs" }),
            },
            done(30, 12, 0),
        ]
    );
}

#[test]
fn parallel_tool_calls_keep_their_index_order() {
    assert_eq!(
        replay("parallel_tool_calls.sse"),
        vec![
            Event::ToolCall {
                session_id: "s-1".to_owned(),
                call_id: "call_a".to_owned(),
                name: "read".to_owned(),
                input: json!({ "path": "README.md" }),
            },
            Event::ToolCall {
                session_id: "s-1".to_owned(),
                call_id: "call_b".to_owned(),
                name: "search".to_owned(),
                input: json!({ "query": "DONE" }),
            },
            done(40, 20, 0),
        ]
    );
}

#[test]
fn a_rate_limited_reply_is_retryable() {
    let mut decoder = decoder();
    decoder.status(429);
    decoder.push(&recorded("rate_limited.json"));
    decoder.finish();

    assert_eq!(
        collect(&mut decoder),
        vec![Event::SessionError {
            session_id: "s-1".to_owned(),
            message: "openai is rate limiting requests (HTTP 429)".to_owned(),
            retryable: true,
        }]
    );
}

#[test]
fn a_refused_key_is_not_retryable_and_names_the_provider() {
    let mut decoder = decoder();
    decoder.status(401);
    decoder.push(&recorded("unauthorized.json"));
    decoder.finish();

    assert_eq!(
        collect(&mut decoder),
        vec![Event::SessionError {
            session_id: "s-1".to_owned(),
            message: "the openai key was refused (HTTP 401); check the key".to_owned(),
            retryable: false,
        }]
    );
}

#[test]
fn a_server_failure_is_retryable() {
    let mut decoder = decoder();
    decoder.status(503);
    decoder.finish();

    assert_eq!(
        collect(&mut decoder),
        vec![Event::SessionError {
            session_id: "s-1".to_owned(),
            message: "openai failed or refused the request (HTTP 503)".to_owned(),
            retryable: true,
        }]
    );
}

#[test]
fn a_stream_without_done_is_retryable() {
    assert_eq!(
        replay("cut_off.sse"),
        vec![
            delta("The file"),
            delta(" is"),
            Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "openai ended the stream before [DONE]".to_owned(),
                retryable: true,
            },
        ]
    );
}

#[test]
fn an_error_sent_mid_stream_ends_the_turn() {
    assert_eq!(
        replay("error_mid_stream.sse"),
        vec![
            delta("The file"),
            Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "openai failed during the reply: upstream overloaded".to_owned(),
                retryable: true,
            },
        ]
    );
}

#[test]
fn a_mid_stream_error_is_retryable_unless_its_code_says_otherwise() {
    let cases = [
        (
            r#"{"error":{"code":429,"message":"slow down"}}"#,
            "openai failed during the reply: slow down",
            true,
        ),
        (
            r#"{"error":{"code":402,"message":"add credits"}}"#,
            "openai failed during the reply: add credits",
            false,
        ),
        (
            r#"{"error":{"code":"400","message":"context is too long"}}"#,
            "openai failed during the reply: context is too long",
            false,
        ),
        (
            r#"{"error":{"code":null,"message":"the server had an error"}}"#,
            "openai failed during the reply: the server had an error",
            true,
        ),
        (
            r#"{"error":"the model crashed"}"#,
            "openai failed during the reply: the model crashed",
            true,
        ),
        (
            r#"{"choices":[{"delta":{},"finish_reason":"error"}]}"#,
            "openai failed during the reply: no reason given",
            true,
        ),
    ];
    for (chunk, message, retryable) in cases {
        let mut decoder = decoder();
        decoder.push(format!("data: {chunk}\n\ndata: [DONE]\n\n").as_bytes());
        decoder.finish();

        assert_eq!(
            collect(&mut decoder),
            vec![Event::SessionError {
                session_id: "s-1".to_owned(),
                message: message.to_owned(),
                retryable,
            }],
            "{chunk}"
        );
    }
}

#[test]
fn a_null_error_is_not_a_failure() {
    let mut decoder = decoder();
    decoder.push(b"data: {\"error\":null,\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n");

    assert_eq!(collect(&mut decoder), vec![delta("hi"), done(0, 0, 0)]);
}

/// How a reply that reached the token limit ends.
fn truncated() -> Event {
    Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        usage: TokenUsage {
            input_tokens: 30,
            output_tokens: 12,
            cache_read_tokens: 0,
        },
        truncated: true,
    }
}

#[test]
fn a_reply_cut_at_the_token_limit_says_so() {
    assert_eq!(replay("token_limit.sse"), vec![delta("The file"), truncated()]);
}

#[test]
fn a_tool_call_cut_at_the_token_limit_is_left_out() {
    assert_eq!(replay("token_limit_in_call.sse"), vec![truncated()]);
}

fn thinking(text: &str) -> Event {
    Event::ThinkingDelta {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: text.to_owned(),
    }
}

#[test]
fn thinking_streams_apart_from_the_reply() {
    assert_eq!(
        replay("thinking.sse"),
        vec![
            thinking("The user wants"),
            thinking(" a count."),
            delta("Three files."),
            done(30, 12, 0),
        ]
    );
}

#[test]
fn thinking_is_read_once_under_either_name_and_before_the_reply() {
    let deltas = [
        r#"{"content":"Yes.","reasoning":"Check it."}"#,
        r#"{"content":"Yes.","reasoning_content":"","reasoning":"Check it."}"#,
        r#"{"content":"Yes.","reasoning_content":"Check it.","reasoning":"Check it."}"#,
    ];
    for fields in deltas {
        let mut decoder = decoder();
        decoder.push(format!("data: {{\"choices\":[{{\"delta\":{fields}}}]}}\n\n").as_bytes());

        assert_eq!(
            collect(&mut decoder),
            vec![thinking("Check it."), delta("Yes.")],
            "{fields}"
        );
    }
}
