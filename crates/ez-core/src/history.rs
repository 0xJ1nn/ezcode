//! The conversation sent to a provider, rebuilt from events and kept valid.

use ez_models::{KeptReply, Message, ToolCall};
use ez_protocol::{Event, MemberState, ModelId, ToolResult};

use crate::code_checks::add_errors;
use crate::compact::summary_message;

/// What a call that never ran, or never finished, reports to the model.
pub const STOPPED: &str = "stopped by the user before it finished";

/// Rebuilds the conversation a session's events describe, ready to send.
pub fn messages_from_events(events: &[Event]) -> Vec<Message> {
    let mut messages = said(events);
    answer_open_calls(&mut messages);
    messages
}

/// The conversation as it was left, with the calls of the last reply still open.
fn said(events: &[Event]) -> Vec<Message> {
    let mut out = Vec::new();
    let mut reply = Reply::default();
    for (at, event) in events.iter().enumerate() {
        match event {
            Event::MessageUser { text, images, .. } => {
                reply.close(&mut out);
                answer_open_calls(&mut out);
                out.push(Message::User { text: text.clone() });
                out.extend(images.iter().cloned().map(Message::Image));
            }
            Event::MessageDelta { text, .. } => {
                if !reply.calls.is_empty() {
                    reply.close(&mut out);
                }
                if reply.is_empty() {
                    answer_open_calls(&mut out);
                }
                reply.text.push_str(text);
            }
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                if reply.is_empty() {
                    answer_open_calls(&mut out);
                }
                reply.calls.push(ToolCall {
                    call_id: call_id.clone(),
                    name: name.clone(),
                    input: input.clone(),
                });
            }
            Event::ReplyKept {
                model, reply: whole, ..
            } => {
                if reply.is_empty() {
                    answer_open_calls(&mut out);
                }
                reply.kept = Some(KeptReply {
                    model: model.clone(),
                    reply: whole.clone(),
                });
            }
            Event::ToolResultEvent { call_id, result, .. } => {
                reply.close(&mut out);
                out.push(Message::Tool {
                    call_id: call_id.clone(),
                    result: result.clone(),
                });
            }
            Event::CodeErrors {
                call_id, errors, more, ..
            } => add_errors(&mut out, call_id, errors, *more),
            Event::MessageDone { .. } => reply.close(&mut out),
            // The part that arrived was not kept: the next try asks for the whole reply again.
            Event::SessionError { .. } => reply = Reply::default(),
            Event::SessionRewound { message_id, .. } => {
                reply = Reply::default();
                let kept = events[..at].iter().position(|event| starts(event, message_id));
                out = messages_from_events(&events[..kept.unwrap_or(at)]);
            }
            Event::SessionCompacted {
                summary,
                kept,
                prompt,
                prompt_images,
                ..
            } => {
                reply.close(&mut out);
                let tail = out.split_off(out.len().saturating_sub(*kept as usize));
                out.clear();
                out.push(summary_message(summary));
                if let Some(prompt) = prompt {
                    out.push(Message::User { text: prompt.clone() });
                    out.extend(prompt_images.iter().cloned().map(Message::Image));
                }
                out.extend(tail);
            }
            Event::SessionStarted { .. }
            | Event::ThinkingDelta { .. }
            | Event::Status { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::ModelSwitched { .. }
            | Event::ModelSteppedIn { .. }
            | Event::PlanChanged { .. }
            | Event::FilesChanged { .. } => {}
        }
    }
    reply.close(&mut out);
    out
}

fn starts(event: &Event, id: &str) -> bool {
    matches!(event, Event::MessageUser { message_id, .. } if message_id == id)
}

/// The calls of the last reply that have no result. The ones before it were answered as it began.
pub(crate) fn open_calls(events: &[Event]) -> Vec<String> {
    answer_open_calls(&mut said(events))
}

/// Gives every call of the last reply that has no result one that says it was stopped, and returns
/// their ids. Providers refuse a conversation in which a call was never answered.
pub fn answer_open_calls(messages: &mut Vec<Message>) -> Vec<String> {
    let Some(at) = messages.iter().rposition(|m| matches!(m, Message::Model { .. })) else {
        return Vec::new();
    };
    let Message::Model { calls, .. } = &messages[at] else {
        return Vec::new();
    };
    let answered = |id: &str| {
        messages[at..]
            .iter()
            .any(|m| matches!(m, Message::Tool { call_id, .. } if call_id == id))
    };
    let open: Vec<String> = calls
        .iter()
        .filter(|call| !answered(&call.call_id))
        .map(|call| call.call_id.clone())
        .collect();
    messages.extend(open.iter().map(|id| Message::Tool {
        call_id: id.clone(),
        result: ToolResult::Error {
            message: STOPPED.to_owned(),
        },
    }));
    open
}

#[derive(Default)]
struct Reply {
    text: String,
    calls: Vec<ToolCall>,
    kept: Option<KeptReply>,
}

impl Reply {
    fn is_empty(&self) -> bool {
        self.text.is_empty() && self.calls.is_empty() && self.kept.is_none()
    }

    fn close(&mut self, out: &mut Vec<Message>) {
        let Reply { text, calls, kept } = std::mem::take(self);
        if !text.is_empty() || !calls.is_empty() {
            out.push(Message::Model { text, calls, kept });
        }
    }
}

/// Whether the conversation, or its plans, are rebuilt from this event.
pub(crate) fn shapes_conversation(event: &Event) -> bool {
    matches!(
        event,
        Event::MessageUser { .. }
            | Event::MessageDelta { .. }
            | Event::ToolCall { .. }
            | Event::ReplyKept { .. }
            | Event::ToolResultEvent { .. }
            | Event::CodeErrors { .. }
            | Event::SessionError { .. }
            | Event::SessionRewound { .. }
            | Event::SessionCompacted { .. }
            | Event::PlanChanged { .. }
    )
}

/// Model announced or switched to by `event`, if any.
pub(crate) fn model_of(event: &Event) -> Option<ModelId> {
    match event {
        Event::SessionStarted { model, .. } | Event::ModelSwitched { model, .. } => Some(model.clone()),
        _ => None,
    }
}

/// Whether a turn runs after this event. `None` when the event does not tell.
pub(crate) fn under_way(event: &Event) -> Option<bool> {
    match event {
        Event::MessageUser { .. } => Some(true),
        Event::Status { state, .. } => Some(*state != MemberState::Idle),
        _ => None,
    }
}

/// Sequence number carried by a `m-<n>` message event.
pub(crate) fn message_number(event: &Event) -> Option<u64> {
    let (Event::MessageUser { message_id, .. }
    | Event::MessageDelta { message_id, .. }
    | Event::ThinkingDelta { message_id, .. }
    | Event::MessageDone { message_id, .. }) = event
    else {
        return None;
    };
    message_id.strip_prefix("m-")?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{STOPPED, messages_from_events, open_calls};
    use ez_models::{Message, ToolCall};
    use ez_protocol::{Event, ToolResult};
    use serde_json::json;

    fn call(id: &str) -> Event {
        Event::ToolCall {
            session_id: "s".to_owned(),
            call_id: id.to_owned(),
            name: "read".to_owned(),
            input: json!({ "path": id }),
        }
    }

    fn result(id: &str) -> Event {
        Event::ToolResultEvent {
            session_id: "s".to_owned(),
            call_id: id.to_owned(),
            result: ToolResult::Ok { output: json!("text") },
        }
    }

    fn user(text: &str) -> Event {
        Event::MessageUser {
            session_id: "s".to_owned(),
            message_id: "m".to_owned(),
            text: text.to_owned(),
            images: Vec::new(),
        }
    }

    fn model_call(id: &str) -> ToolCall {
        ToolCall {
            call_id: id.to_owned(),
            name: "read".to_owned(),
            input: json!({ "path": id }),
        }
    }

    #[test]
    fn calls_made_together_stay_in_one_reply() {
        let messages = messages_from_events(&[user("go"), call("a"), call("b"), result("a"), result("b")]);
        assert_eq!(
            messages[1],
            Message::Model {
                text: String::new(),
                calls: vec![model_call("a"), model_call("b")],
                kept: None,
            }
        );
        assert_eq!(messages.len(), 4);
    }

    fn delta(text: &str) -> Event {
        Event::MessageDelta {
            session_id: "s".to_owned(),
            message_id: "m-2".to_owned(),
            text: text.to_owned(),
        }
    }

    fn done(message_id: &str) -> Event {
        Event::MessageDone {
            session_id: "s".to_owned(),
            message_id: message_id.to_owned(),
            usage: ez_protocol::TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
            truncated: false,
            model: None,
        }
    }

    #[test]
    fn only_the_calls_of_the_last_reply_are_open() {
        assert_eq!(open_calls(&[user("go"), call("a"), done("m")]), ["a"]);
        assert!(open_calls(&[user("go"), call("a"), done("m"), user("again")]).is_empty());
        assert!(open_calls(&[user("go"), call("a"), done("m"), delta("again"), done("m-2")]).is_empty());
        assert!(open_calls(&[user("go"), call("a"), result("a")]).is_empty());
    }

    #[test]
    fn a_call_without_a_result_is_answered_before_a_new_reply() {
        for first_done in [false, true] {
            let mut events = vec![user("go"), call("a")];
            if first_done {
                events.push(done("m"));
            }
            events.extend([delta("again"), done("m-2")]);
            let messages = messages_from_events(&events);
            assert_eq!(messages[0], Message::User { text: "go".to_owned() }, "{first_done}");
            assert_eq!(
                messages[1],
                Message::Model {
                    text: String::new(),
                    calls: vec![model_call("a")],
                    kept: None,
                },
                "{first_done}"
            );
            assert_eq!(
                messages[2],
                Message::Tool {
                    call_id: "a".to_owned(),
                    result: ToolResult::Error {
                        message: STOPPED.to_owned(),
                    },
                },
                "{first_done}"
            );
            assert_eq!(
                messages[3],
                Message::Model {
                    text: "again".to_owned(),
                    calls: Vec::new(),
                    kept: None,
                },
                "{first_done}"
            );
            assert_eq!(messages.len(), 4, "{first_done}");
        }
    }

    #[test]
    fn a_call_cut_off_by_a_crash_is_answered_before_the_next_message() {
        let messages = messages_from_events(&[user("go"), call("a"), call("b"), result("a"), user("again")]);
        assert_eq!(
            messages[3],
            Message::Tool {
                call_id: "b".to_owned(),
                result: ToolResult::Error {
                    message: STOPPED.to_owned()
                },
            }
        );
        assert_eq!(
            messages[4],
            Message::User {
                text: "again".to_owned()
            }
        );
    }
}
