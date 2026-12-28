//! How a reply ends when the stream does not go as planned.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::time::Duration;

use ez_models::bedrock::BedrockDecoder;
use ez_models::gemini::GeminiDecoder;
use ez_models::openai_chat::ChatDecoder;
use ez_models::openai_responses::ResponsesDecoder;
use ez_models::{Message, OpenAiChat, Provider, ReplyDecoder, Request};
use ez_protocol::{Event, ModelId};
use futures_core::Stream;
use serde_json::{Value, json};

fn events(decoder: &mut impl ReplyDecoder, body: &[u8]) -> Vec<Event> {
    decoder.push(body);
    decoder.finish();
    std::iter::from_fn(|| decoder.next_event()).collect()
}

/// The one error a reply ended with, and whether it may be tried again.
fn error(events: &[Event]) -> Option<(&str, bool)> {
    match events {
        [.., Event::SessionError { message, retryable, .. }] => Some((message, *retryable)),
        _ => None,
    }
}

fn names(events: &[Event]) -> Vec<&str> {
    let calls = events.iter().filter_map(|event| match event {
        Event::ToolCall { name, .. } => Some(name.as_str()),
        _ => None,
    });
    calls.collect()
}

#[test]
fn a_gemini_stream_cut_off_runs_none_of_its_calls() {
    let part = r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"shell","args":{}}}]}}]}"#;
    let mut decoder = GeminiDecoder::new("google", "s", "m");
    let cut = events(&mut decoder, format!("{part}\n\n").as_bytes());
    assert!(error(&cut).is_some_and(|(_, retryable)| retryable), "{cut:?}");
    assert!(names(&cut).is_empty());
}

#[test]
fn a_prompt_gemini_blocks_is_an_error() {
    let mut decoder = GeminiDecoder::new("google", "s", "m");
    let blocked = events(
        &mut decoder,
        b"data: {\"promptFeedback\":{\"blockReason\":\"PROHIBITED_CONTENT\"}}\n\n",
    );
    assert!(error(&blocked).is_some_and(|(message, retryable)| message.contains("PROHIBITED_CONTENT") && !retryable));
}

/// One frame of the AWS event stream, with the header that names what it holds.
fn frame(header: &str, name: &str, payload: &Value) -> Vec<u8> {
    let payload = payload.to_string();
    let mut headers = vec![header.len() as u8];
    headers.extend_from_slice(header.as_bytes());
    headers.push(7);
    headers.extend_from_slice(&(name.len() as u16).to_be_bytes());
    headers.extend_from_slice(name.as_bytes());
    let total = (16 + headers.len() + payload.len()) as u32;
    let mut frame = total.to_be_bytes().to_vec();
    frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    frame.extend_from_slice(&[0; 4]);
    frame.extend_from_slice(&headers);
    frame.extend_from_slice(payload.as_bytes());
    frame.extend_from_slice(&[0; 4]);
    frame
}

#[test]
fn a_bedrock_frame_is_known_by_its_header() {
    let event = |name: &str, payload: Value| frame(":event-type", name, &payload);
    let body = [
        event("messageStart", json!({ "role": "assistant" })),
        event(
            "contentBlockDelta",
            json!({ "contentBlockIndex": 0, "delta": { "text": "hi" } }),
        ),
        event(
            "contentBlockStart",
            json!({ "contentBlockIndex": 1, "start": { "toolUse": { "toolUseId": "t1", "name": "read" } } }),
        ),
        event(
            "contentBlockDelta",
            json!({ "contentBlockIndex": 1, "delta": { "toolUse": { "input": "{\"path\":\"a\"}" } } }),
        ),
        event("messageStop", json!({ "stopReason": "tool_use" })),
        event("metadata", json!({ "usage": { "inputTokens": 4, "outputTokens": 2 } })),
    ]
    .concat();
    let all = events(&mut BedrockDecoder::new("s", "m"), &body);
    assert!(
        matches!(&all[0], Event::MessageDelta { text, .. } if text == "hi"),
        "{all:?}"
    );
    assert!(matches!(&all[1], Event::ToolCall { call_id, input, .. } if call_id == "t1" && input["path"] == "a"));
    assert!(matches!(&all[2], Event::MessageDone { usage, .. } if usage.input_tokens == 4));
    let cut = events(&mut BedrockDecoder::new("s", "m"), &body[..body.len() / 2]);
    assert!(error(&cut).is_some_and(|(_, retryable)| retryable) && names(&cut).is_empty());
}

#[test]
fn bedrock_blocks_are_kept_with_their_signature() {
    let event = |name: &str, payload: Value| frame(":event-type", name, &payload);
    let delta = |index: u64, delta: Value| {
        event(
            "contentBlockDelta",
            json!({ "contentBlockIndex": index, "delta": delta }),
        )
    };
    let body = [
        delta(0, json!({ "reasoningContent": { "text": "h" } })),
        delta(0, json!({ "reasoningContent": { "text": "m" } })),
        delta(0, json!({ "reasoningContent": { "signature": "s" } })),
        delta(1, json!({ "text": "Reading." })),
        event(
            "contentBlockStart",
            json!({ "contentBlockIndex": 2, "start": { "toolUse": { "toolUseId": "t", "name": "read" } } }),
        ),
        delta(2, json!({ "toolUse": { "input": "{}" } })),
        event("messageStop", json!({ "stopReason": "tool_use" })),
        event("metadata", json!({ "usage": {} })),
    ]
    .concat();
    let mut decoder = BedrockDecoder::new("s", "m");
    decoder.for_model(ModelId {
        provider: "bedrock".to_owned(),
        id: "claude".to_owned(),
    });
    let all = events(&mut decoder, &body);
    let kept = all.iter().find_map(|event| match event {
        Event::ReplyKept { reply, .. } => Some(reply.clone()),
        _ => None,
    });
    let whole = json!([
        { "reasoningContent": { "reasoningText": { "text": "hm", "signature": "s" } } },
        { "text": "Reading." },
        { "toolUse": { "toolUseId": "t", "name": "read", "input": {} } },
    ]);
    assert_eq!(kept, Some(whole));
}

#[test]
fn an_error_inside_a_bedrock_stream_is_told() {
    for (name, again) in [("throttlingException", true), ("validationException", false)] {
        let body = frame(":exception-type", name, &json!({ "message": "why" }));
        let all = events(&mut BedrockDecoder::new("s", "m"), &body);
        assert!(
            error(&all).is_some_and(|(message, retryable)| message.contains("why") && retryable == again),
            "{all:?}"
        );
    }
}

#[test]
fn calls_of_the_responses_api_keep_the_order_they_were_made_in() {
    let mut body = String::new();
    for (id, name) in [("fc_z", "read"), ("fc_a", "write"), ("fc_m", "shell")] {
        let item = json!({ "item": { "id": id, "call_id": id, "type": "function_call", "name": name } });
        body.push_str(&format!("event: response.output_item.added\ndata: {item}\n\n"));
    }
    body.push_str("event: response.completed\ndata: {\"response\":{}}\n\n");
    let all = events(&mut ResponsesDecoder::new("openai", "s", "m"), body.as_bytes());
    assert_eq!(names(&all), ["read", "write", "shell"]);
}

#[test]
fn a_chat_server_may_leave_out_the_done_marker_once_the_model_is_done() {
    let body = b"data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}]}\n\n";
    let all = events(&mut ChatDecoder::new("local", "s", "m"), body);
    assert!(
        matches!(all.last(), Some(Event::MessageDone { truncated: false, .. })),
        "{all:?}"
    );
}

#[test]
fn a_reply_nobody_reads_any_more_closes_its_connection() {
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind: {listener:?}");
    let Ok(listener) = listener else { return };
    let address = listener.local_addr().map(|at| at.to_string()).unwrap_or_default();
    let (closed, was_closed) = channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut buffer = [0_u8; 4096];
        let _ = stream.read(&mut buffer);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n",
        );
        // Returns nothing once the other side has gone.
        let _ = closed.send(stream.read(&mut buffer).unwrap_or(0));
    });
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let done = runtime.is_ok_and(|runtime| {
        runtime.block_on(async {
            let Ok(provider) = OpenAiChat::new("local", format!("http://{address}"), "") else {
                return false;
            };
            let mut stream = Box::pin(provider.stream(Request {
                session_id: "s".to_owned(),
                message_id: "m".to_owned(),
                model: ModelId {
                    provider: "local".to_owned(),
                    id: "x".to_owned(),
                },
                messages: vec![Message::User { text: "hi".to_owned() }],
                tools: Vec::new(),
                effort: ez_protocol::Effort::Medium,
                limits: ez_models::Limits::default(),
            }));
            let first = poll_fn(|cx| stream.as_mut().poll_next(cx)).await;
            drop(stream);
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;
            matches!(first, Some(Event::MessageDelta { .. }))
        })
    });
    assert!(done);
    assert_eq!(was_closed.recv_timeout(Duration::from_secs(5)), Ok(0));
}
