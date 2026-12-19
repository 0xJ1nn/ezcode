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
