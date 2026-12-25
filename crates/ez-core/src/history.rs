//! The conversation sent to a provider, rebuilt from events and kept valid.

use ez_models::{KeptReply, Message, ToolCall};
use ez_protocol::{Event, ToolResult};

use crate::compact::summary_message;

/// What a call that never ran, or never finished, reports to the model.
pub const STOPPED: &str = "stopped by the user before it finished";

/// Rebuilds the conversation a session's events describe, ready to send.
pub fn messages_from_events(events: &[Event]) -> Vec<Message> {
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
            Event::MessageDelta { text, .. } => reply.text.push_str(text),
            Event::ToolCall {
                call_id, name, input, ..
            } => reply.calls.push(ToolCall {
                call_id: call_id.clone(),
                name: name.clone(),
                input: input.clone(),
            }),
            Event::ReplyKept {
                model, reply: whole, ..
            } => {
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
            | Event::MessageDone { .. }
            | Event::Status { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::ModelSwitched { .. }
            | Event::FilesChanged { .. } => {}
        }
    }
    reply.close(&mut out);
    answer_open_calls(&mut out);
    out
}

fn starts(event: &Event, id: &str) -> bool {
    matches!(event, Event::MessageUser { message_id, .. } if message_id == id)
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
    fn close(&mut self, out: &mut Vec<Message>) {
        let Reply { text, calls, kept } = std::mem::take(self);
        if !text.is_empty() || !calls.is_empty() {
            out.push(Message::Model { text, calls, kept });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{STOPPED, messages_from_events};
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
