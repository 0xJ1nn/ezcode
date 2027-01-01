//! Prints the events of a headless turn as they come.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{EventBus, visible_text};
use ez_protocol::{Event, ToolResult};
use tokio_util::sync::CancellationToken;

use super::Output;
use crate::output;

pub(super) fn spawn_printer(
    bus: &EventBus,
    output: Output,
    cancel: CancellationToken,
    broken: Arc<AtomicBool>,
    fatal: Arc<Mutex<Option<String>>>,
) -> tokio::task::JoinHandle<()> {
    let mut events = bus.subscribe();
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            match output {
                Output::Events => {
                    let line = match serde_json::to_string(&event) {
                        Ok(line) => line,
                        Err(error) => {
                            *fatal.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(format!("cannot encode a JSON event: {error}"));
                            cancel.cancel();
                            break;
                        }
                    };
                    if let Err(error) = output::line(&line) {
                        if error.kind() == std::io::ErrorKind::BrokenPipe {
                            broken.store(true, Ordering::SeqCst);
                        } else {
                            *fatal.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(format!("cannot write a JSON event: {error}"));
                        }
                        cancel.cancel();
                        break;
                    }
                }
                Output::Text => {
                    if let Some(line) = beside_reply(&event) {
                        output::error_line(&line);
                    }
                }
            }
        }
    })
}

/// What the user reads beside the reply: a call that failed, and a model that did not answer.
fn beside_reply(event: &Event) -> Option<String> {
    if let Event::ToolResultEvent {
        result: ToolResult::Error { message },
        ..
    } = event
    {
        return Some(format!("ez: {}", visible_text(message)));
    }
    if let Event::ModelSteppedIn { model, reason, .. } = event {
        return Some(visible_text(&format!("ez: {reason}; {model} steps in")));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::beside_reply;
    use ez_protocol::{Event, ModelId, ToolResult};

    #[test]
    fn a_failed_call_is_escaped_for_stderr() {
        let event = Event::ToolResultEvent {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            result: ToolResult::Error {
                message: "denied\u{1b}[2J".to_owned(),
            },
        };
        assert_eq!(beside_reply(&event).as_deref(), Some("ez: denied\\u{1b}[2J"));
        let event = Event::ToolResultEvent {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            result: ToolResult::Ok {
                output: serde_json::json!({"ok": true}),
            },
        };
        assert_eq!(beside_reply(&event), None);
    }

    #[test]
    fn a_model_that_steps_in_is_named_with_the_reason() {
        let model = |provider: &str| ModelId {
            provider: provider.to_owned(),
            id: "large".to_owned(),
        };
        let event = Event::ModelSteppedIn {
            session_id: "s-1".to_owned(),
            model: model("second"),
            instead_of: model("first"),
            reason: "first is overloaded".to_owned(),
        };
        let line = beside_reply(&event);
        assert_eq!(line.as_deref(), Some("ez: first is overloaded; second/large steps in"));
    }
}
