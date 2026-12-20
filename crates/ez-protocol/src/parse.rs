//! Reading one event from JSON, with the failure path in the error.

use thiserror::Error;

use crate::event::Event;

/// Why a piece of JSON is not an event.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseError {
    /// The text is not JSON, so no event could be read; the line and column say where it stopped.
    #[error("{message}")]
    Syntax {
        /// The line the parser stopped on.
        line: usize,
        /// The column the parser stopped on.
        column: usize,
        /// What the parser reported.
        message: String,
    },
    /// The JSON is well formed but is not an event, or an event field is wrong.
    #[error("at {path}: {message}")]
    Event {
        /// The event tag being read, or `type` when that tag itself is missing or not text.
        path: String,
        /// What the reader reported about that event.
        message: String,
    },
}

/// Reads one event from JSON, naming the event and field that failed.
pub fn parse_event(json: &str) -> Result<Event, ParseError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|error| ParseError::Syntax {
        line: error.line(),
        column: error.column(),
        message: error.to_string(),
    })?;
    let path = value
        .get("type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("type")
        .to_owned();
    serde_json::from_value(value).map_err(|error| ParseError::Event {
        path,
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{ParseError, parse_event};

    #[test]
    fn reads_an_event() {
        let json = r#"{"type":"message.delta","session_id":"s-1","message_id":"m-1","text":"Add"}"#;
        assert_eq!(
            parse_event(json),
            Ok(crate::event::Event::MessageDelta {
                session_id: "s-1".to_owned(),
                message_id: "m-1".to_owned(),
                text: "Add".to_owned(),
            })
        );
    }

    /// The position a syntax error named, or zeroes when the text had another fate.
    fn syntax_failure(json: &str) -> (usize, usize) {
        match parse_event(json) {
            Err(ParseError::Syntax { line, column, .. }) => (line, column),
            Err(ParseError::Event { .. }) => (0, 0),
            Ok(_) => (0, 0),
        }
    }

    /// The path and message an event error named, or a stand-in naming another fate.
    fn event_failure(json: &str) -> (String, String) {
        match parse_event(json) {
            Err(ParseError::Event { path, message }) => (path, message),
            Err(ParseError::Syntax { message, .. }) => ("syntax".to_owned(), message),
            Ok(event) => ("parsed".to_owned(), format!("{event:?}")),
        }
    }

    #[test]
    fn names_the_syntax_position() {
        let (line, column) = syntax_failure(r#"{"type":"message.user","#);
        assert_eq!(line, 1);
        assert!(column > 0);
    }

    #[test]
    fn names_the_event_that_failed() {
        let (path, message) = event_failure(r#"{"type":"message.user","session_id":"s-1"}"#);
        assert_eq!(path, "message.user");
        assert!(message.contains("missing field `message_id`"), "{message}");
    }

    #[test]
    fn names_the_type_field_when_it_is_missing() {
        let (path, _) = event_failure(r#"{"session_id":"s-1"}"#);
        assert_eq!(path, "type");
    }

    #[test]
    fn an_unknown_tag_is_refused() {
        let (path, message) = event_failure(r#"{"type":"session.finished","session_id":"s-1"}"#);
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
            let (found_path, found_message) = event_failure(json);
            assert_eq!(found_path, path, "{json}");
            assert!(found_message.contains(message), "{json}: {found_message}");
        }
    }
}
