//! Detects repeated tool calls that make no progress and nudges or pauses the turn.

use std::collections::VecDeque;

use ez_protocol::{ApprovalReply, MemberState, Question, ToolResult};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::gate::ApprovalGate;
use crate::session::Session;
use crate::turn::TurnEnd;

/// How many recent tool calls are kept to spot repeating patterns or short cycles.
const RECENT_CALLS: usize = 16;
/// How many identical call-and-result pairs in the window trigger a nudge to the model.
const NUDGE_REPEATS: usize = 3;
/// How many identical call-and-result pairs in the window pause the turn for the user.
const PAUSE_REPEATS: usize = 5;

/// What the loop guard asks the turn loop to do after a tool call finishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LoopAction {
    /// Progress looks normal; keep going.
    Continue,
    /// Append this short note to the newest tool result so the model changes course.
    Nudge(String),
    /// Pause and ask the user whether to continue, steer, or stop.
    Pause {
        /// The tool name that kept repeating.
        tool: String,
        /// How many matching repeats were seen in the recent window.
        repeats: usize,
    },
}

/// Tracks recent `(call, result)` fingerprints inside a single turn.
#[derive(Debug, Default)]
pub(crate) struct LoopGuard {
    recent: VecDeque<(u64, u64)>,
    nudged: bool,
}

impl LoopGuard {
    /// Clears history at the start of a turn or after the user allows continuing.
    pub(crate) fn reset(&mut self) {
        self.recent.clear();
        self.nudged = false;
    }

    /// Records one finished tool call and returns whether the turn should nudge or pause.
    pub(crate) fn observe(&mut self, name: &str, input: &Value, result: &ToolResult) -> LoopAction {
        let pair = (hash_call(name, input), hash_result(result));
        self.recent.push_back(pair);
        while self.recent.len() > RECENT_CALLS {
            self.recent.pop_front();
        }
        let repeats = self.recent.iter().filter(|seen| **seen == pair).count();
        if repeats >= PAUSE_REPEATS {
            return LoopAction::Pause {
                tool: name.to_owned(),
                repeats,
            };
        }
        if repeats >= NUDGE_REPEATS && !self.nudged {
            self.nudged = true;
            return LoopAction::Nudge(format!(
                "[note: you called `{name}` with the same arguments {repeats} times and got the same result; try a different approach or explain what is blocking you]"
            ));
        }
        LoopAction::Continue
    }
}

/// Appends a note to a tool result without touching any earlier message in the conversation.
pub(crate) fn append_note(result: &mut ToolResult, note: &str) {
    match result {
        ToolResult::Ok { output } => {
            let text = output.as_str().map_or_else(|| output.to_string(), str::to_owned);
            *output = Value::String(format!("{text}\n\n{note}"));
        }
        ToolResult::Pictures { text, .. } | ToolResult::Error { message: text } => {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(note);
        }
    }
}

impl Session {
    /// Pauses when a tool call keeps repeating with the same result. Returns `Some(end)` if the turn stops.
    pub(crate) async fn pause_loop<G: ApprovalGate>(
        &mut self,
        tool: &str,
        repeats: usize,
        gate: &G,
        cancel: &CancellationToken,
    ) -> Option<TurnEnd> {
        let summary = format!("`{tool}` repeated {repeats} times with the same result");
        if !gate.asks_user() {
            let reason = format!("stopped: {summary} without making progress");
            return Some(self.fail_turn(reason, false, None, ez_protocol::ErrorCause::Other));
        }
        let question = Question {
            verb: "Continue repeating".to_owned(),
            target: tool.to_owned(),
            detail: vec![
                summary,
                "Allow to keep going, send a message to steer, or deny to stop this turn.".to_owned(),
            ],
            untrusted: true,
        };
        self.emit_status(MemberState::NeedsYou);
        let reply = tokio::select! {
            biased;
            () = cancel.cancelled() => return Some(self.stop_turn().await),
            reply = gate.approve(&question) => reply,
        };
        self.emit_status(MemberState::Tool);
        match reply {
            ApprovalReply::AllowOnce | ApprovalReply::AllowAlways | ApprovalReply::Recheck => {
                self.loops.reset();
                None
            }
            ApprovalReply::Reply(text) => {
                self.loops.reset();
                self.say(&text, Vec::new());
                None
            }
            ApprovalReply::Deny => Some(self.stop_turn().await),
        }
    }
}

/// Deterministic FNV-1a 64-bit hash of a tool name and canonical JSON input.
fn hash_call(name: &str, input: &Value) -> u64 {
    let mut state = Fnv64::new();
    state.write_str(name);
    state.write_byte(0);
    hash_value(&mut state, input);
    state.finish()
}

/// Deterministic FNV-1a 64-bit hash of a tool result.
fn hash_result(result: &ToolResult) -> u64 {
    let mut state = Fnv64::new();
    match result {
        ToolResult::Ok { output } => {
            state.write_byte(1);
            hash_value(&mut state, output);
        }
        ToolResult::Pictures { text, images } => {
            state.write_byte(2);
            state.write_str(text);
            state.write_u64(images.len() as u64);
        }
        ToolResult::Error { message } => {
            state.write_byte(3);
            state.write_str(message);
        }
    }
    state.finish()
}

/// Hashes JSON canonically so object key order does not defeat duplicate detection.
fn hash_value(state: &mut Fnv64, value: &Value) {
    match value {
        Value::Null => state.write_byte(0),
        Value::Bool(flag) => {
            state.write_byte(1);
            state.write_byte(u8::from(*flag));
        }
        Value::Number(num) => {
            state.write_byte(2);
            state.write_str(&num.to_string());
        }
        Value::String(text) => {
            state.write_byte(3);
            state.write_str(text);
        }
        Value::Array(items) => {
            state.write_byte(4);
            state.write_u64(items.len() as u64);
            for item in items {
                hash_value(state, item);
            }
        }
        Value::Object(map) => {
            state.write_byte(5);
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by_key(|(left, _)| *left);
            state.write_u64(entries.len() as u64);
            for (key, val) in entries {
                state.write_str(key);
                state.write_byte(0);
                hash_value(state, val);
            }
        }
    }
}

struct Fnv64(u64);

impl Fnv64 {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write_byte(&mut self, byte: u8) {
        self.0 ^= u64::from(byte);
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
    }

    fn write_str(&mut self, text: &str) {
        for byte in text.as_bytes() {
            self.write_byte(*byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.write_byte(byte);
        }
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use ez_protocol::ToolResult;
    use serde_json::json;

    use super::{LoopAction, LoopGuard, append_note};

    #[test]
    fn nudges_at_three_repeats_and_pauses_at_five() {
        let mut guard = LoopGuard::default();
        let result = ToolResult::Error {
            message: "old_text not found".to_owned(),
        };
        assert_eq!(
            guard.observe("edit", &json!({ "a": 1, "b": 2 }), &result),
            LoopAction::Continue
        );
        assert_eq!(
            guard.observe("edit", &json!({ "b": 2, "a": 1 }), &result),
            LoopAction::Continue
        );
        assert!(matches!(
            guard.observe("edit", &json!({ "a": 1, "b": 2 }), &result),
            LoopAction::Nudge(note) if note.contains("3 times")
        ));
        assert_eq!(
            guard.observe("edit", &json!({ "a": 1, "b": 2 }), &result),
            LoopAction::Continue
        );
        assert_eq!(
            guard.observe("edit", &json!({ "a": 1, "b": 2 }), &result),
            LoopAction::Pause {
                tool: "edit".to_owned(),
                repeats: 5
            }
        );
    }

    #[test]
    fn detects_two_call_cycles() {
        let mut guard = LoopGuard::default();
        let ok = ToolResult::Ok { output: json!("same") };
        for step in 0..4 {
            let a = guard.observe("read", &json!({ "path": "a.rs" }), &ok);
            let b = guard.observe("read", &json!({ "path": "b.rs" }), &ok);
            if step == 2 {
                assert!(matches!(a, LoopAction::Nudge(_)));
                assert_eq!(b, LoopAction::Continue);
            }
        }
        assert!(matches!(
            guard.observe("read", &json!({ "path": "a.rs" }), &ok),
            LoopAction::Pause { repeats: 5, .. }
        ));
    }

    #[test]
    fn append_note_updates_only_the_given_result() {
        let mut ok = ToolResult::Ok {
            output: json!("line 1"),
        };
        append_note(&mut ok, "[note]");
        assert_eq!(
            ok,
            ToolResult::Ok {
                output: json!("line 1\n\n[note]")
            }
        );
    }
}
