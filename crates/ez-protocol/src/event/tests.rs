//! Every event read, written back and refused.

use super::{ChangedFile, Event, FileKind, MemberState, ModelId, TokenUsage, ToolResult};
use crate::image::{Image, ImageType};
use crate::parse::{ParseError, parse_event};
use serde_json::json;
use std::sync::Arc;

/// One wire tag, and where removing a variant's arm is a compile error.
fn tag(event: &Event) -> &'static str {
    match event {
        Event::SessionStarted { .. } => "session.started",
        Event::MessageUser { .. } => "message.user",
        Event::ThinkingDelta { .. } => "thinking.delta",
        Event::MessageDelta { .. } => "message.delta",
        Event::MessageDone { .. } => "message.done",
        Event::ReplyKept { .. } => "reply.kept",
        Event::Status { .. } => "status",
        Event::ToolCall { .. } => "tool.call",
        Event::ToolResultEvent { .. } => "tool.result",
        Event::SessionError { .. } => "session.error",
        Event::SessionRetrying { .. } => "session.retrying",
        Event::TurnStopped { .. } => "turn.stopped",
        Event::SessionRewound { .. } => "session.rewound",
        Event::SessionCompacted { .. } => "session.compacted",
        Event::ModelSwitched { .. } => "model.switched",
        Event::FilesChanged { .. } => "files.changed",
    }
}

/// One valid event: its JSON, its wire tag and the value it parses to.
struct Valid {
    /// The JSON a surface or a log holds.
    json: &'static str,
    /// The tag in that JSON.
    tag: &'static str,
    /// What the JSON means.
    event: Event,
}

/// The events that open and end a session.
fn session_events() -> Vec<Valid> {
    vec![
        Valid {
            json: r#"{"type":"session.started","session_id":"s-1","cwd":"/work","model":{"provider":"openai","id":"gpt-5"},"at":"2026-12-19T10:00:00Z"}"#,
            tag: "session.started",
            event: Event::SessionStarted {
                session_id: "s-1".to_owned(),
                cwd: "/work".to_owned(),
                model: ModelId {
                    provider: "openai".to_owned(),
                    id: "gpt-5".to_owned(),
                },
                at: "2026-12-19T10:00:00Z".to_owned(),
            },
        },
        Valid {
            json: r#"{"type":"session.error","session_id":"s-1","message":"the provider dropped the stream","retryable":true}"#,
            tag: "session.error",
            event: Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "the provider dropped the stream".to_owned(),
                retryable: true,
                retry_after_ms: None,
            },
        },
        Valid {
            json: r#"{"type":"session.error","session_id":"s-1","message":"openai is rate limiting requests","retryable":true,"retry_after_ms":2500}"#,
            tag: "session.error",
            event: Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "openai is rate limiting requests".to_owned(),
                retryable: true,
                retry_after_ms: Some(2500),
            },
        },
        Valid {
            json: r#"{"type":"session.retrying","session_id":"s-1","message":"openai is rate limiting requests","attempt":1,"wait_ms":1000}"#,
            tag: "session.retrying",
            event: Event::SessionRetrying {
                session_id: "s-1".to_owned(),
                message: "openai is rate limiting requests".to_owned(),
                attempt: 1,
                wait_ms: 1000,
            },
        },
        Valid {
            json: r#"{"type":"turn.stopped","session_id":"s-1"}"#,
            tag: "turn.stopped",
            event: Event::TurnStopped {
                session_id: "s-1".to_owned(),
            },
        },
    ]
}

/// The events that change what the conversation holds.
fn history_events() -> Vec<Valid> {
    vec![
        Valid {
            json: r#"{"type":"session.rewound","session_id":"s-1","turn":3,"message_id":"m-9","restored":["a.rs"],"kept":[]}"#,
            tag: "session.rewound",
            event: Event::SessionRewound {
                session_id: "s-1".to_owned(),
                turn: 3,
                message_id: "m-9".to_owned(),
                restored: vec!["a.rs".to_owned()],
                kept: Vec::new(),
            },
        },
        Valid {
            json: r#"{"type":"session.compacted","session_id":"s-1","summary":"We added retries.","kept":2}"#,
            tag: "session.compacted",
            event: Event::SessionCompacted {
                session_id: "s-1".to_owned(),
                summary: "We added retries.".to_owned(),
                kept: 2,
                prompt: None,
                prompt_images: Vec::new(),
            },
        },
        Valid {
            json: r#"{"type":"files.changed","session_id":"s-1","files":[{"path":"a.rs","kind":"added","added":3,"removed":0}]}"#,
            tag: "files.changed",
            event: Event::FilesChanged {
                session_id: "s-1".to_owned(),
                files: vec![ChangedFile {
                    path: "a.rs".to_owned(),
                    kind: FileKind::Added,
                    added: 3,
                    removed: 0,
                }],
            },
        },
        Valid {
            json: r#"{"type":"model.switched","session_id":"s-1","model":{"provider":"openai","id":"gpt-5"}}"#,
            tag: "model.switched",
            event: Event::ModelSwitched {
                session_id: "s-1".to_owned(),
                model: ModelId {
                    provider: "openai".to_owned(),
                    id: "gpt-5".to_owned(),
                },
            },
        },
    ]
}

/// The events that carry a user message, its streamed reply and the end of that reply.
fn message_events() -> Vec<Valid> {
    vec![
        Valid {
            json: r#"{"type":"reply.kept","session_id":"s-1","message_id":"m-2","model":{"provider":"google","id":"g"},"reply":[1]}"#,
            tag: "reply.kept",
            event: Event::ReplyKept {
                session_id: "s-1".to_owned(),
                message_id: "m-2".to_owned(),
                model: ModelId {
                    provider: "google".to_owned(),
                    id: "g".to_owned(),
                },
                reply: json!([1]),
            },
        },
        Valid {
            json: r#"{"type":"message.user","session_id":"s-1","message_id":"m-1","text":"Add the event types"}"#,
            tag: "message.user",
            event: Event::MessageUser {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                text: "Add the event types".to_owned(),
                images: Vec::new(),
            },
        },
        Valid {
            json: r#"{"type":"message.user","session_id":"s-1","message_id":"m-1","text":"@a.png","images":[{"media_type":"image/png","data":"iVBO"}]}"#,
            tag: "message.user",
            event: Event::MessageUser {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                text: "@a.png".to_owned(),
                images: vec![Arc::new(Image {
                    media_type: ImageType::Png,
                    data: "iVBO".to_owned(),
                })],
            },
        },
        Valid {
            json: r#"{"type":"thinking.delta","session_id":"s-1","message_id":"m-1","text":"The types come first"}"#,
            tag: "thinking.delta",
            event: Event::ThinkingDelta {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                text: "The types come first".to_owned(),
            },
        },
        Valid {
            json: r#"{"type":"message.delta","session_id":"s-1","message_id":"m-1","text":"Add the"}"#,
            tag: "message.delta",
            event: Event::MessageDelta {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                text: "Add the".to_owned(),
            },
        },
        Valid {
            json: r#"{"type":"message.done","session_id":"s-1","message_id":"m-1","usage":{"input_tokens":120,"output_tokens":48,"cache_read_tokens":64,"cache_write_tokens":0},"truncated":false}"#,
            tag: "message.done",
            event: Event::MessageDone {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                usage: TokenUsage {
                    input_tokens: 120,
                    output_tokens: 48,
                    cache_read_tokens: 64,
                    cache_write_tokens: 0,
                },
                truncated: false,
            },
        },
    ]
}

/// The events that show a crew member at work and the tools it runs.
fn crew_events() -> Vec<Valid> {
    vec![
        Valid {
            json: r#"{"type":"status","session_id":"s-1","member":"builder","state":"needs_you"}"#,
            tag: "status",
            event: Event::Status {
                session_id: "s-1".to_owned(),
                member: "builder".to_owned(),
                state: MemberState::NeedsYou,
            },
        },
        Valid {
            json: r#"{"type":"tool.call","session_id":"s-1","call_id":"c-1","name":"read","input":{"path":"crates/ez-protocol/src/event.rs"}}"#,
            tag: "tool.call",
            event: Event::ToolCall {
                session_id: "s-1".to_owned(),
                call_id: "c-1".to_owned(),
                name: "read".to_owned(),
                input: json!({ "path": "crates/ez-protocol/src/event.rs" }),
            },
        },
        Valid {
            json: r#"{"type":"tool.result","session_id":"s-1","call_id":"c-1","result":{"type":"ok","output":"the file"}}"#,
            tag: "tool.result",
            event: Event::ToolResultEvent {
                session_id: "s-1".to_owned(),
                call_id: "c-1".to_owned(),
                result: ToolResult::Ok {
                    output: json!("the file"),
                },
            },
        },
    ]
}

#[test]
fn every_event_parses_and_writes_back() {
    let cases = session_events()
        .into_iter()
        .chain(message_events())
        .chain(history_events())
        .chain(crew_events());
    for case in cases {
        assert_eq!(parse_event(case.json), Ok(case.event.clone()), "{}", case.json);
        assert_eq!(tag(&case.event), case.tag);
        assert_eq!(case.event.session_id(), "s-1");
        assert_eq!(
            serde_json::to_value(&case.event).ok(),
            serde_json::from_str::<serde_json::Value>(case.json).ok(),
            "{}",
            case.json
        );
    }
}

/// The path and message a fixture failed with, or a stand-in that names what went wrong.
fn failure(json: &str) -> (String, String) {
    match parse_event(json) {
        Err(ParseError::Event { path, message }) => (path, message),
        Err(ParseError::Syntax { message, .. }) => ("syntax".to_owned(), message),
        Ok(event) => ("parsed".to_owned(), format!("{event:?}")),
    }
}

#[test]
fn every_event_refuses_an_invalid_value() {
    let cases = [
        (
            r#"{"type":"session.started","session_id":"s-1","model":{"provider":"openai","id":"gpt-5"},"at":"2026-12-19T10:00:00Z"}"#,
            "session.started",
            "missing field `cwd`",
        ),
        (
            r#"{"type":"message.user","session_id":"s-1","message_id":"m-1","text":7}"#,
            "message.user",
            "invalid type",
        ),
        (
            r#"{"type":"thinking.delta","session_id":"s-1","message_id":"m-1"}"#,
            "thinking.delta",
            "missing field `text`",
        ),
        (
            r#"{"type":"message.delta","session_id":"s-1","text":"Add the"}"#,
            "message.delta",
            "missing field `message_id`",
        ),
        (
            r#"{"type":"message.done","session_id":"s-1","message_id":"m-1","usage":{"input_tokens":120,"output_tokens":48},"truncated":false}"#,
            "message.done",
            "missing field `cache_read_tokens`",
        ),
        (
            r#"{"type":"reply.kept","session_id":"s-1","message_id":2,"model":{"provider":"google","id":"g"},"reply":[1]}"#,
            "reply.kept",
            "invalid type",
        ),
        (
            r#"{"type":"status","session_id":"s-1","member":"builder","state":"busy"}"#,
            "status",
            "unknown variant `busy`",
        ),
        (
            r#"{"type":"tool.call","session_id":"s-1","call_id":"c-1","name":"read"}"#,
            "tool.call",
            "missing field `input`",
        ),
        (
            r#"{"type":"tool.result","session_id":"s-1","call_id":"c-1","result":{"type":"unsupported"}}"#,
            "tool.result",
            "unknown variant `unsupported`",
        ),
        (
            r#"{"type":"session.error","session_id":"s-1","message":"the provider dropped the stream","retryable":"yes"}"#,
            "session.error",
            "invalid type",
        ),
        (
            r#"{"type":"session.error","session_id":"s-1","message":"the provider dropped the stream","retryable":true,"retry_after_ms":"soon"}"#,
            "session.error",
            "invalid type",
        ),
        (
            r#"{"type":"session.retrying","session_id":"s-1","message":"busy","attempt":1}"#,
            "session.retrying",
            "missing field `wait_ms`",
        ),
        (
            r#"{"type":"turn.stopped"}"#,
            "turn.stopped",
            "missing field `session_id`",
        ),
        (
            r#"{"type":"session.rewound","session_id":"s-1","turn":"3","message_id":"m-9","restored":[],"kept":[]}"#,
            "session.rewound",
            "invalid type",
        ),
        (
            r#"{"type":"session.compacted","session_id":"s-1","summary":"We added retries.","kept":"two"}"#,
            "session.compacted",
            "invalid type",
        ),
        (
            r#"{"type":"model.switched","session_id":"s-1","model":"gpt-5"}"#,
            "model.switched",
            "invalid type",
        ),
        (
            r#"{"type":"files.changed","session_id":"s-1","files":[{"path":"a.rs","kind":"renamed","added":3,"removed":0}]}"#,
            "files.changed",
            "unknown variant `renamed`",
        ),
    ];
    for (json, path, message) in cases {
        let (found_path, found_message) = failure(json);
        assert_eq!(found_path, path, "{json}");
        assert!(found_message.contains(message), "{json}: {found_message}");
    }
}

#[test]
fn invalid_json_reports_where_it_stopped() {
    let (path, message) = failure(r#"{"type": "#);
    assert_eq!(path, "syntax");
    assert!(message.contains("line 1"), "{message}");
    assert!(message.contains("column"), "{message}");
}
