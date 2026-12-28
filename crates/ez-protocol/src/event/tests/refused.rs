//! Events that are refused, each with the place and the reason.

use crate::parse::{ParseError, parse_event};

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
            r#"{"type":"plan.changed","session_id":"s-1","plan_id":"c-1","plan":{"say":"Why.","steps":[]},"state":{"type":"open"}}"#,
            "plan.changed",
            "missing field `check`",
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
            r#"{"type":"code.errors","session_id":"s-1","call_id":"c-1","errors":[{"path":"a","line":-1,"column":1,"message":"x"}]}"#,
            "code.errors",
            "invalid value",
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
