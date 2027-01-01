//! Every event read and written back.

mod refused;

use super::{ChangedFile, CodeError, Event, FileKind, MemberState, ModelId, TokenUsage, ToolResult};
use crate::error_cause::ErrorCause;
use crate::image::{Image, ImageType};
use crate::parse::parse_event;
use crate::plan_mode::{Plan, PlanState, PlanStep};
use crate::settings::PermissionMode;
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
        Event::CodeErrors { .. } => "code.errors",
        Event::PlanChanged { .. } => "plan.changed",
        Event::SessionError { .. } => "session.error",
        Event::SessionRetrying { .. } => "session.retrying",
        Event::TurnStopped { .. } => "turn.stopped",
        Event::SessionRewound { .. } => "session.rewound",
        Event::SessionCompacted { .. } => "session.compacted",
        Event::ModelSwitched { .. } => "model.switched",
        Event::ModelSteppedIn { .. } => "model.stepped_in",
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
                cause: ErrorCause::Other,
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
                cause: ErrorCause::Other,
            },
        },
        Valid {
            json: r#"{"type":"session.error","session_id":"s-1","message":"the openai key was refused","retryable":false,"cause":"key"}"#,
            tag: "session.error",
            event: Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "the openai key was refused".to_owned(),
                retryable: false,
                retry_after_ms: None,
                cause: ErrorCause::Key,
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

/// A plan at each point of its life.
fn plan_events() -> Vec<Valid> {
    let event = |state| Event::PlanChanged {
        session_id: "s-1".to_owned(),
        plan_id: "c-1".to_owned(),
        plan: Plan {
            say: "Why.".to_owned(),
            steps: vec![PlanStep {
                text: "Do it".to_owned(),
                file: Some("a.rs".to_owned()),
            }],
            check: "cargo test".to_owned(),
        },
        state,
    };
    let accepted = PlanState::Accepted {
        mode: PermissionMode::Build,
        message_id: "m-3".to_owned(),
    };
    let texts = [
        r#"{"type":"plan.changed","session_id":"s-1","plan_id":"c-1","plan":{"say":"Why.","steps":[{"text":"Do it","file":"a.rs"}],"check":"cargo test"},"state":{"type":"open"}}"#,
        r#"{"type":"plan.changed","session_id":"s-1","plan_id":"c-1","plan":{"say":"Why.","steps":[{"text":"Do it","file":"a.rs"}],"check":"cargo test"},"state":{"type":"put_away"}}"#,
        r#"{"type":"plan.changed","session_id":"s-1","plan_id":"c-1","plan":{"say":"Why.","steps":[{"text":"Do it","file":"a.rs"}],"check":"cargo test"},"state":{"type":"accepted","mode":"build","message_id":"m-3"}}"#,
    ];
    let states = [PlanState::Open, PlanState::PutAway, accepted];
    let valid = |(json, state)| Valid {
        json,
        tag: "plan.changed",
        event: event(state),
    };
    texts.into_iter().zip(states).map(valid).collect()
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
        Valid {
            json: r#"{"type":"model.stepped_in","session_id":"s-1","model":{"provider":"openai","id":"gpt-5"},"instead_of":{"provider":"local","id":"small"},"reason":"local does not answer"}"#,
            tag: "model.stepped_in",
            event: Event::ModelSteppedIn {
                session_id: "s-1".to_owned(),
                model: ModelId {
                    provider: "openai".to_owned(),
                    id: "gpt-5".to_owned(),
                },
                instead_of: ModelId {
                    provider: "local".to_owned(),
                    id: "small".to_owned(),
                },
                reason: "local does not answer".to_owned(),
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
                model: None,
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
        Valid {
            json: r#"{"type":"code.errors","session_id":"s-1","call_id":"c-1","errors":[{"path":"src/a.rs","line":3,"column":5,"message":"mismatched types"}],"more":2}"#,
            tag: "code.errors",
            event: Event::CodeErrors {
                session_id: "s-1".to_owned(),
                call_id: "c-1".to_owned(),
                errors: vec![CodeError {
                    path: "src/a.rs".to_owned(),
                    line: 3,
                    column: 5,
                    message: "mismatched types".to_owned(),
                }],
                more: 2,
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
        .chain(plan_events())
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
