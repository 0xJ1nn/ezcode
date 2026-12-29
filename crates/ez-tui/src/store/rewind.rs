//! The turns a session can go back to, as the rewind dialog lists them.

use ez_protocol::{MemberState, TokenUsage};

use crate::store::{Mark, SessionView, TranscriptItem};

impl SessionView {
    /// Takes everything from a message on out of the conversation, and says where it went back to.
    pub(super) fn go_back(&mut self, turn: u64, message: &str, restored: usize, kept: &[String]) {
        let began = |item: &TranscriptItem| matches!(item, TranscriptItem::User { id, .. } | TranscriptItem::Building { id, .. } if id == message);
        if let Some(at) = self.transcript.iter().position(began) {
            self.transcript.truncate(at);
            self.drawn.clear();
            self.context_from = self.context_from.min(at);
        }
        self.reconcile_after_rewind();
        self.transcript.push(TranscriptItem::Notice {
            mark: Mark::Back,
            text: rewound(turn, restored, kept),
            summary_tokens: 0,
        });
    }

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
            let sets = |item: &TranscriptItem| matches!(item, TranscriptItem::Tool { call_id: id, .. } | TranscriptItem::Building { id, .. } if id == set_by);
            transcript.iter().any(sets)
        });
        self.todo = self.todo_lists.last().map(|(_, todo)| todo.clone()).unwrap_or_default();
        self.follow_todo();
    }
}

fn rewound(turn: u64, restored: usize, kept: &[String]) -> String {
    let place = if turn == 0 {
        "the start".to_owned()
    } else {
        format!("turn {turn}")
    };
    let mut text = format!("rewound to {place}");
    match restored {
        0 => {}
        1 => text.push_str(" · 1 file restored"),
        many => text.push_str(&format!(" · {many} files restored")),
    }
    if !kept.is_empty() {
        text.push_str(&format!(" · kept {}, changed outside ez", kept.join(", ")));
    }
    text
}
