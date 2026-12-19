//! The events a session publishes, one variant per state change on the wire.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The provider and model that produced a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelId {
    /// The provider that serves the model, such as `openai`.
    pub provider: String,
    /// The model's identifier inside that provider.
    pub id: String,
}

/// What one turn cost, in tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenUsage {
    /// Tokens the model read this turn.
    pub input_tokens: u64,
    /// Tokens the model wrote this turn.
    pub output_tokens: u64,
    /// Input tokens the provider served from its prompt cache.
    pub cache_read_tokens: u64,
}

/// How a tool call ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum ToolResult {
    /// The tool ran, and this is what it returned.
    Ok {
        /// The tool's output, in the shape that tool defines.
        output: serde_json::Value,
    },
    /// The tool refused or failed, with what the reader needs to act on.
    Error {
        /// Why the call produced no result.
        message: String,
    },
}

/// What a crew member is doing, as the crew list shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MemberState {
    /// Waiting for work.
    Idle,
    /// The model is thinking.
    Thinking,
    /// A tool call is running.
    Tool,
    /// Waiting on the user.
    NeedsYou,
}

/// One state change in a session, the contract every surface renders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Event {
    /// A session opened in a working directory with its first model.
    #[serde(rename = "session.started")]
    SessionStarted {
        /// The session's identifier.
        session_id: String,
        /// The working directory the session runs in.
        cwd: String,
        /// The model the session starts with.
        model: ModelId,
        /// When the session opened, as an RFC 3339 timestamp.
        at: String,
    },
    /// The user sent a message.
    #[serde(rename = "message.user")]
    MessageUser {
        /// The session the message belongs to.
        session_id: String,
        /// The message's identifier.
        message_id: String,
        /// What the user wrote.
        text: String,
    },
    /// The model streamed another chunk of its reply.
    #[serde(rename = "message.delta")]
    MessageDelta {
        /// The session the reply belongs to.
        session_id: String,
        /// The identifier shared by every chunk of this reply.
        message_id: String,
        /// The chunk, appended to the chunks before it.
        text: String,
    },
    /// The model finished its reply.
    #[serde(rename = "message.done")]
    MessageDone {
        /// The session the reply belongs to.
        session_id: String,
        /// The identifier the reply's chunks carried.
        message_id: String,
        /// What the reply cost.
        usage: TokenUsage,
    },
    /// A crew member changed what it is doing.
    #[serde(rename = "status")]
    Status {
        /// The session the crew member works in.
        session_id: String,
        /// The crew member's role.
        member: String,
        /// What that role is doing now.
        state: MemberState,
    },
    /// The model asked for a tool.
    #[serde(rename = "tool.call")]
    ToolCall {
        /// The session the call belongs to.
        session_id: String,
        /// The identifier the result will carry.
        call_id: String,
        /// The tool's name.
        name: String,
        /// The arguments the model passed, in the tool's own shape.
        input: serde_json::Value,
    },
    /// A tool finished or failed.
    #[serde(rename = "tool.result")]
    ToolResultEvent {
        /// The session the call belongs to.
        session_id: String,
        /// The identifier the call carried.
        call_id: String,
        /// What the call produced.
        result: ToolResult,
    },
    /// The session failed, and says whether another attempt may work.
    #[serde(rename = "session.error")]
    SessionError {
        /// The session that failed.
        session_id: String,
        /// What went wrong, in words the user can act on.
        message: String,
        /// Whether asking again may succeed.
        retryable: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::{Event, MemberState, ModelId, TokenUsage, ToolResult};
    use crate::parse::{ParseError, parse_event};
    use serde_json::json;

    /// One wire tag, and where removing a variant's arm is a compile error.
    fn tag(event: &Event) -> &'static str {
        match event {
            Event::SessionStarted { .. } => "session.started",
            Event::MessageUser { .. } => "message.user",
            Event::MessageDelta { .. } => "message.delta",
            Event::MessageDone { .. } => "message.done",
            Event::Status { .. } => "status",
            Event::ToolCall { .. } => "tool.call",
            Event::ToolResultEvent { .. } => "tool.result",
            Event::SessionError { .. } => "session.error",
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
                },
            },
        ]
    }

    /// The events that carry a user message, its streamed reply and the end of that reply.
    fn message_events() -> Vec<Valid> {
        vec![
            Valid {
                json: r#"{"type":"message.user","session_id":"s-1","message_id":"m-1","text":"Add the event types"}"#,
                tag: "message.user",
                event: Event::MessageUser {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    text: "Add the event types".to_owned(),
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
                json: r#"{"type":"message.done","session_id":"s-1","message_id":"m-1","usage":{"input_tokens":120,"output_tokens":48,"cache_read_tokens":64}}"#,
                tag: "message.done",
                event: Event::MessageDone {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    usage: TokenUsage {
                        input_tokens: 120,
                        output_tokens: 48,
                        cache_read_tokens: 64,
                    },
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
            .chain(crew_events());
        for case in cases {
            assert_eq!(parse_event(case.json), Ok(case.event.clone()), "{}", case.json);
            assert_eq!(tag(&case.event), case.tag);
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
                r#"{"type":"message.delta","session_id":"s-1","text":"Add the"}"#,
                "message.delta",
                "missing field `message_id`",
            ),
            (
                r#"{"type":"message.done","session_id":"s-1","message_id":"m-1","usage":{"input_tokens":120,"output_tokens":48}}"#,
                "message.done",
                "missing field `cache_read_tokens`",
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
        ];
        for (json, path, message) in cases {
            let (found_path, found_message) = failure(json);
            assert_eq!(found_path, path, "{json}");
            assert!(found_message.contains(message), "{json}: {found_message}");
        }
    }

    #[test]
    fn an_unknown_tag_is_refused() {
        let (path, message) = failure(r#"{"type":"session.finished","session_id":"s-1"}"#);
        assert_eq!(path, "session.finished");
        assert!(message.contains("unknown variant `session.finished`"), "{message}");
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let cases = [
            (
                r#"{"type":"message.user","session_id":"s-1","message_id":"m-1","text":"hi","extra":true}"#,
                "message.user",
                "unknown field `extra`",
            ),
            (
                r#"{"type":"session.started","session_id":"s-1","cwd":"/work","model":{"provider":"openai","id":"gpt-5","context":1},"at":"2026-12-19T10:00:00Z"}"#,
                "session.started",
                "unknown field `context`",
            ),
            (
                r#"{"type":"tool.result","session_id":"s-1","call_id":"c-1","result":{"type":"ok","output":"the file","more":1}}"#,
                "tool.result",
                "unknown field `more`",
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
}
