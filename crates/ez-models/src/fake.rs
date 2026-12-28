//! A provider that answers from a script, so a test needs no network and no key.

use std::pin::Pin;
use std::sync::{Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::vec::IntoIter;

use ez_protocol::{ErrorCause, Event, TokenUsage};
use futures_core::Stream;
use serde_json::Value;

use crate::provider::{Provider, Request};

/// One turn of a script: what the model says on one call to `stream`.
#[derive(Debug, Clone, PartialEq)]
pub enum FakeTurn {
    /// Chunks of a reply, streamed in order before the reply is done.
    Text(Vec<String>),
    /// A request that the named tool run with these arguments.
    Tool {
        /// The tool's name.
        name: String,
        /// The arguments the tool receives.
        input: Value,
    },
    /// A failure of the turn, and whether asking again may succeed.
    Error {
        /// What went wrong, in words the user can act on.
        message: String,
        /// Whether another attempt may work.
        retryable: bool,
    },
    /// A retryable failure that tells how long to wait before asking again.
    RetryAfter {
        /// What went wrong, in words the user can act on.
        message: String,
        /// How long the provider asked to wait, in milliseconds.
        retry_after_ms: u64,
    },
}

/// A provider that plays back a script, consuming one turn per call.
pub struct FakeProvider {
    script: Mutex<Script>,
}

/// The turns still to play and the requests already received.
struct Script {
    turns: IntoIter<FakeTurn>,
    requests: Vec<Request>,
}

impl FakeProvider {
    /// Starts a provider whose next call plays the first turn of `script`.
    pub fn new(script: Vec<FakeTurn>) -> Self {
        let script = Script {
            turns: script.into_iter(),
            requests: Vec::new(),
        };
        Self {
            script: Mutex::new(script),
        }
    }

    /// Every request the provider received, oldest first.
    pub fn requests(&self) -> Vec<Request> {
        self.lock().requests.clone()
    }

    /// The script, even if a panic elsewhere poisoned the lock: the vectors stay consistent.
    fn lock(&self) -> MutexGuard<'_, Script> {
        match self.script.lock() {
            Ok(script) => script,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl Provider for FakeProvider {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        let mut script = self.lock();
        script.requests.push(request.clone());
        let events = match script.turns.next() {
            Some(turn) => turn_events(turn, &request),
            None => vec![Event::SessionError {
                session_id: request.session_id,
                message: "fake provider script exhausted".to_owned(),
                retryable: false,
                retry_after_ms: None,
                cause: ErrorCause::Other,
            }],
        };
        Scripted {
            events: events.into_iter(),
        }
    }
}

/// The events one call yields, decided when `stream` is called.
struct Scripted {
    events: IntoIter<Event>,
}

impl Stream for Scripted {
    type Item = Event;

    fn poll_next(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Option<Event>> {
        Poll::Ready(self.get_mut().events.next())
    }
}

/// The events the turn produces, in the order a session publishes them.
fn turn_events(turn: FakeTurn, request: &Request) -> Vec<Event> {
    match turn {
        FakeTurn::Text(chunks) => {
            let mut events: Vec<Event> = chunks
                .into_iter()
                .map(|text| Event::MessageDelta {
                    session_id: request.session_id.clone(),
                    message_id: request.message_id.clone(),
                    text,
                })
                .collect();
            // A fake chunk is one token, so a test can read the count straight off its script.
            let output_tokens = events.len() as u64;
            events.push(Event::MessageDone {
                session_id: request.session_id.clone(),
                message_id: request.message_id.clone(),
                usage: TokenUsage {
                    input_tokens: 0,
                    output_tokens,
                    cache_read_tokens: 0,
                    cache_write_tokens: 0,
                },
                truncated: false,
                model: None,
            });
            events
        }
        FakeTurn::Tool { name, input } => vec![
            Event::ToolCall {
                session_id: request.session_id.clone(),
                call_id: format!("call-{}", request.message_id),
                name,
                input,
            },
            Event::MessageDone {
                session_id: request.session_id.clone(),
                message_id: request.message_id.clone(),
                usage: TokenUsage {
                    input_tokens: 0,
                    output_tokens: 0,
                    cache_read_tokens: 0,
                    cache_write_tokens: 0,
                },
                truncated: false,
                model: None,
            },
        ],
        FakeTurn::Error { message, retryable } => vec![Event::SessionError {
            session_id: request.session_id.clone(),
            message,
            retryable,
            retry_after_ms: None,
            cause: ErrorCause::Other,
        }],
        FakeTurn::RetryAfter {
            message,
            retry_after_ms,
        } => vec![Event::SessionError {
            session_id: request.session_id.clone(),
            message,
            retryable: true,
            retry_after_ms: Some(retry_after_ms),
            cause: ErrorCause::Other,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::{FakeProvider, FakeTurn};
    use crate::provider::{Message, Provider, Request};
    use ez_protocol::{ErrorCause, Event, ModelId, TokenUsage};
    use futures_core::Stream;
    use serde_json::json;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    /// A request whose events carry `message_id`, so calls are told apart by their reply.
    fn request(message_id: &str) -> Request {
        Request {
            session_id: "s-1".to_owned(),
            message_id: message_id.to_owned(),
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            messages: vec![Message::User {
                text: "read the file".to_owned(),
            }],
            tools: Vec::new(),
            effort: ez_protocol::Effort::Medium,
            limits: crate::provider::Limits::default(),
        }
    }

    /// Drains a stream whose events are all ready, without a runtime or a sleep.
    fn collect(stream: impl Stream<Item = Event>) -> Vec<Event> {
        let mut stream = pin!(stream);
        let mut context = Context::from_waker(Waker::noop());
        let mut events = Vec::new();
        while let Poll::Ready(Some(event)) = stream.as_mut().poll_next(&mut context) {
            events.push(event);
        }
        events
    }

    #[test]
    fn text_streams_every_chunk_then_done() {
        let provider = FakeProvider::new(vec![FakeTurn::Text(vec![
            "the file".to_owned(),
            " is short".to_owned(),
        ])]);

        let events = collect(provider.stream(request("m-1")));

        assert_eq!(
            events,
            vec![
                Event::MessageDelta {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    text: "the file".to_owned(),
                },
                Event::MessageDelta {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    text: " is short".to_owned(),
                },
                Event::MessageDone {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    usage: TokenUsage {
                        input_tokens: 0,
                        output_tokens: 2,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                    },
                    truncated: false,
                    model: None,
                },
            ]
        );
    }

    #[test]
    fn a_tool_turn_asks_for_the_tool_then_finishes_the_message() {
        let provider = FakeProvider::new(vec![FakeTurn::Tool {
            name: "read".to_owned(),
            input: json!({ "path": "crates/ez-models/src/fake.rs" }),
        }]);

        let events = collect(provider.stream(request("m-1")));

        assert_eq!(
            events,
            vec![
                Event::ToolCall {
                    session_id: "s-1".to_owned(),
                    call_id: "call-m-1".to_owned(),
                    name: "read".to_owned(),
                    input: json!({ "path": "crates/ez-models/src/fake.rs" }),
                },
                Event::MessageDone {
                    session_id: "s-1".to_owned(),
                    message_id: "m-1".to_owned(),
                    usage: TokenUsage {
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                    },
                    truncated: false,
                    model: None,
                },
            ]
        );
    }

    #[test]
    fn an_error_turn_fails_the_session() {
        let provider = FakeProvider::new(vec![FakeTurn::Error {
            message: "the provider dropped the stream".to_owned(),
            retryable: true,
        }]);

        let events = collect(provider.stream(request("m-1")));

        assert_eq!(
            events,
            vec![Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "the provider dropped the stream".to_owned(),
                retryable: true,
                retry_after_ms: None,
                cause: ErrorCause::Other,
            }]
        );
    }

    #[test]
    fn a_call_past_the_script_reports_exhaustion() {
        let provider = FakeProvider::new(vec![FakeTurn::Text(vec!["only turn".to_owned()])]);
        let _ = collect(provider.stream(request("m-1")));

        let events = collect(provider.stream(request("m-2")));

        assert_eq!(
            events,
            vec![Event::SessionError {
                session_id: "s-1".to_owned(),
                message: "fake provider script exhausted".to_owned(),
                retryable: false,
                retry_after_ms: None,
                cause: ErrorCause::Other,
            }]
        );
    }

    #[test]
    fn turns_play_in_the_order_the_script_lists_them() {
        let provider = FakeProvider::new(vec![
            FakeTurn::Text(vec!["first".to_owned()]),
            FakeTurn::Text(vec!["second".to_owned()]),
        ]);

        let first = collect(provider.stream(request("m-1")));
        let second = collect(provider.stream(request("m-2")));

        assert!(matches!(&first[0], Event::MessageDelta { text, .. } if text == "first"));
        assert!(matches!(&second[0], Event::MessageDelta { text, .. } if text == "second"));
    }

    #[test]
    fn requests_lists_every_call_including_one_past_the_script() {
        let provider = FakeProvider::new(vec![FakeTurn::Text(vec!["hi".to_owned()])]);
        let _ = collect(provider.stream(request("m-1")));
        let _ = collect(provider.stream(request("m-2")));

        let received: Vec<String> = provider
            .requests()
            .into_iter()
            .map(|request| request.message_id)
            .collect();

        assert_eq!(received, ["m-1", "m-2"]);
    }
}
