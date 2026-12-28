//! What a session says about itself beside the conversation: its list of things to do, and how much its model holds.

use ez_client::reading::{TodoItem, read_todo};
use ez_protocol::{Event, PlanState};

use crate::tale::plan_mode::to_do;

/// How many bytes of a summary make a token, about.
const BYTES_A_TOKEN: u64 = 4;

/// The facts of one session.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// What is to be done.
    pub todo: Vec<TodoItem>,
    /// How many tokens the model held after its last answer.
    pub held: u64,
    /// Each message you sent, with what was held and what was to be done before it.
    before: Vec<(String, u64, Vec<TodoItem>)>,
    /// The message that has a plan built, and the steps of the plan.
    taken: Option<(String, Vec<TodoItem>)>,
}

impl Facts {
    /// Takes in what happened.
    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::MessageUser { message_id, .. } => {
                self.before.push((message_id.clone(), self.held, self.todo.clone()));
                if let Some((_, steps)) = self.taken.take_if(|(id, _)| id == message_id) {
                    self.todo = steps;
                }
            }
            Event::MessageDone { usage, .. } => {
                self.held = usage.input_tokens + usage.cache_read_tokens + usage.output_tokens;
            }
            Event::ToolCall { name, input, .. } if name == "todo" => {
                if let Some(todo) = read_todo(input) {
                    self.todo = todo;
                }
            }
            Event::PlanChanged {
                plan,
                state: PlanState::Accepted { message_id, .. },
                ..
            } => self.taken = Some((message_id.clone(), to_do(plan))),
            Event::SessionCompacted { summary, .. } => {
                self.held = (summary.len() as u64).div_ceil(BYTES_A_TOKEN);
            }
            Event::SessionRewound { message_id, .. } => {
                if let Some(at) = self.before.iter().position(|(id, ..)| id == message_id) {
                    let (_, held, todo) = self.before.swap_remove(at);
                    self.before.truncate(at);
                    (self.held, self.todo) = (held, todo);
                }
            }
            Event::SessionStarted { .. }
            | Event::ThinkingDelta { .. }
            | Event::MessageDelta { .. }
            | Event::ReplyKept { .. }
            | Event::Status { .. }
            | Event::ToolCall { .. }
            | Event::ToolResultEvent { .. }
            | Event::SessionError { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::ModelSwitched { .. }
            | Event::FilesChanged { .. }
            | Event::CodeErrors { .. }
            | Event::PlanChanged { .. }
            | Event::ModelSteppedIn { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use ez_protocol::{Event, TokenUsage};
    use serde_json::json;

    use super::Facts;

    fn wrote(id: &str) -> Event {
        Event::MessageUser {
            session_id: "s".to_owned(),
            message_id: id.to_owned(),
            text: "Go on".to_owned(),
            images: Vec::new(),
        }
    }

    fn answered(input_tokens: u64) -> Event {
        Event::MessageDone {
            session_id: "s".to_owned(),
            message_id: "a".to_owned(),
            usage: TokenUsage {
                input_tokens,
                output_tokens: 20,
                cache_read_tokens: 300,
                cache_write_tokens: 0,
            },
            truncated: false,
            model: None,
        }
    }

    fn planned(items: &serde_json::Value) -> Event {
        Event::ToolCall {
            session_id: "s".to_owned(),
            call_id: "c".to_owned(),
            name: "todo".to_owned(),
            input: json!({ "items": items }),
        }
    }

    #[test]
    fn going_back_brings_back_what_was_known_then() {
        let mut facts = Facts::default();
        let one = json!([{ "text": "Read", "status": "done" }]);
        let two = json!([{ "text": "Read", "status": "done" }, { "text": "Write", "status": "pending" }]);
        for event in [
            wrote("1"),
            planned(&one),
            answered(100),
            wrote("2"),
            planned(&two),
            answered(900),
        ] {
            facts.apply(&event);
        }
        assert_eq!((facts.held, facts.todo.len()), (1220, 2));
        facts.apply(&Event::SessionRewound {
            session_id: "s".to_owned(),
            turn: 1,
            message_id: "2".to_owned(),
            restored: Vec::new(),
            kept: Vec::new(),
        });
        assert_eq!((facts.held, facts.todo.len()), (420, 1));
    }

    #[test]
    fn a_summary_is_all_the_model_still_holds() {
        let mut facts = Facts::default();
        facts.apply(&answered(100));
        facts.apply(&Event::SessionCompacted {
            session_id: "s".to_owned(),
            summary: "We added retries.".to_owned(),
            kept: 0,
            prompt: None,
            prompt_images: Vec::new(),
        });
        assert_eq!(facts.held, 5);
    }
}
