//! The turns a session can go back to, as the rewind dialog lists them.

use ez_protocol::{MemberState, TokenUsage};
use serde::{Deserialize, Serialize};

use crate::store::{SessionView, TranscriptItem};

/// A turn the session can go back to, and what going back would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewindPoint {
    /// The turn that stays; 0 is the start of the session.
    pub turn: u64,
    /// The start of the message that began it.
    pub label: String,
    /// Each file that would change, and how.
    pub files: Vec<(String, FileEffect)>,
}

/// What going back does to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileEffect {
    /// Its last change is undone; this many lines were added and removed.
    Undone {
        /// Lines the session added.
        added: usize,
        /// Lines the session removed.
        removed: usize,
    },
    /// The session made it, so it goes.
    Removed,
    /// It changed outside the session and stays as it is.
    Kept,
}

impl SessionView {
    /// Rebuilds totals, context, the to-do list and running state from the turns that remain after a rewind.
    pub(super) fn reconcile_after_rewind(&mut self) {
        let mut usage = TokenUsage {
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        };
        let mut cost = 0.0;
        let mut context = 0u64;
        let mut context_from = 0usize;
        let mut summary = 0u64;
        let mut unpriced = false;
        for (index, item) in self.transcript.iter().enumerate() {
            match item {
                TranscriptItem::TurnEnd {
                    usage: turn,
                    cost_micros,
                    context_tokens,
                    unpriced: was_unpriced,
                    ..
                } => {
                    usage.input_tokens = usage.input_tokens.saturating_add(turn.input_tokens);
                    usage.output_tokens = usage.output_tokens.saturating_add(turn.output_tokens);
                    usage.cache_read_tokens = usage.cache_read_tokens.saturating_add(turn.cache_read_tokens);
                    usage.cache_write_tokens = usage.cache_write_tokens.saturating_add(turn.cache_write_tokens);
                    cost += *cost_micros as f64 / 1_000_000.0;
                    context = *context_tokens;
                    unpriced |= *was_unpriced;
                }
                TranscriptItem::Notice {
                    summary_tokens: tokens, ..
                } if *tokens > 0 => {
                    summary = *tokens;
                    context_from = index;
                    context = *tokens;
                }
                _ => {}
            }
        }
        self.usage = usage;
        self.cost_usd = cost;
        self.context_summary_tokens = summary;
        self.context_from = context_from;
        self.context_tokens = if context > 0 { context } else { summary };
        self.unpriced = unpriced;
        self.turn_unpriced = false;
        self.turn_active = false;
        self.turn_started_ms = None;
        self.turn_ran_ms = 0;
        self.turn_start_usage = usage;
        self.turn_start_cost = cost;
        self.member_state = MemberState::Idle;
        self.pending_approval = None;
        self.steering.clear();
        let transcript = &self.transcript;
        self.todo_lists.retain(|(set_by, _)| {
            let is_call =
                |item: &TranscriptItem| matches!(item, TranscriptItem::Tool { call_id, .. } if call_id == set_by);
            transcript.iter().any(is_call)
        });
        self.todo = self.todo_lists.last().map(|(_, todo)| todo.clone()).unwrap_or_default();
    }
}
