//! Event folding reducer mapping `ez-protocol` events onto `AppState`.

use ez_protocol::{Event, MemberState, TokenUsage, ToolResult};

use crate::store::{AppState, Mark, TranscriptItem, tool_text};

impl AppState {
    /// Folds one incoming `ez-protocol` event into the transcript and header state.
    pub fn apply_event(&mut self, event: Event) {
        match event {
            Event::SessionStarted { cwd, model, .. } => {
                self.cwd = cwd;
                self.model = model;
            }
            Event::MessageUser { message_id, text, .. } => {
                if !self.turn_active {
                    self.turn_active = true;
                    self.turn_started_ms = Some(self.tick_ms);
                    self.turn_start_usage = self.usage;
                    self.turn_start_cost = self.cost_usd;
                }
                if self.session_title == "new session" {
                    self.session_title = text.lines().next().unwrap_or("session").chars().take(36).collect();
                    if let Some(open) = self.open_sessions.get_mut(self.current_tab) {
                        open.title = self.session_title.clone();
                    }
                }
                self.transcript.push(TranscriptItem::User {
                    id: message_id,
                    at: short_time(self.tick_ms),
                    text,
                });
            }
            Event::ThinkingDelta { text, .. } => {
                if let Some(TranscriptItem::Thinking {
                    text: buf, ended_ms, ..
                }) = self.transcript.last_mut()
                {
                    buf.push_str(&text);
                    *ended_ms = None;
                } else {
                    self.finish_thinking();
                    self.transcript.push(TranscriptItem::Thinking {
                        at: short_time(self.tick_ms),
                        text,
                        started_ms: self.tick_ms,
                        ended_ms: None,
                        open: false,
                    });
                }
            }
            Event::MessageDelta { text, .. } => {
                self.finish_thinking();
                if let Some(TranscriptItem::Reply { text: buf, .. }) = self.transcript.last_mut() {
                    buf.push_str(&text);
                } else {
                    self.transcript.push(TranscriptItem::Reply {
                        at: short_time(self.tick_ms),
                        text,
                    });
                }
            }
            Event::MessageDone { usage, truncated, .. } => {
                self.finish_thinking();
                self.usage.input_tokens = self.usage.input_tokens.saturating_add(usage.input_tokens);
                self.usage.output_tokens = self.usage.output_tokens.saturating_add(usage.output_tokens);
                self.usage.cache_read_tokens = self.usage.cache_read_tokens.saturating_add(usage.cache_read_tokens);
                if let Some(cost) = self.catalog.get(&self.model).and_then(|m| m.cost_usd(usage)) {
                    self.cost_usd += cost;
                }
                if truncated {
                    self.transcript.push(TranscriptItem::note(
                        "reply reached token limit; partial tool calls dropped".to_owned(),
                    ));
                }
            }
            Event::Status { state, .. } => {
                self.member_state = state;
                if state != MemberState::Thinking {
                    self.finish_thinking();
                }
                if state == MemberState::Idle {
                    self.pending_approval = None;
                    self.finish_turn();
                }
            }
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                self.finish_thinking();
                self.transcript.push(TranscriptItem::Tool {
                    call_id,
                    arg: tool_text::subject(&name, &input),
                    name,
                    output: None,
                    failed: false,
                    started_ms: self.tick_ms,
                    ended_ms: None,
                });
            }
            Event::ToolResultEvent { call_id, result, .. } => {
                let (text, failed) = match result {
                    ToolResult::Ok { output } => (tool_text::output(&output), false),
                    ToolResult::Error { message } => (message, true),
                };
                let now = self.tick_ms;
                for item in self.transcript.iter_mut().rev() {
                    if let TranscriptItem::Tool {
                        call_id: id,
                        output,
                        failed: f,
                        ended_ms,
                        ..
                    } = item
                        && id == &call_id
                    {
                        *output = Some(text);
                        *f = failed;
                        *ended_ms = Some(now);
                        break;
                    }
                }
            }
            Event::SessionRetrying {
                message,
                attempt,
                wait_ms,
                ..
            } => {
                self.finish_thinking();
                self.transcript.push(TranscriptItem::note(format!(
                    "{message} · try {} in {}s",
                    attempt + 1,
                    wait_ms / 1000
                )));
            }
            Event::TurnStopped { .. } => {
                self.pending_approval = None;
                self.transcript.push(TranscriptItem::note("stopped".to_owned()));
            }
            Event::SessionRewound {
                turn,
                message_id,
                restored,
                kept,
                ..
            } => {
                let hidden =
                    |item: &TranscriptItem| matches!(item, TranscriptItem::User { id, .. } if *id == message_id);
                if let Some(at) = self.transcript.iter().position(hidden) {
                    self.transcript.truncate(at);
                }
                self.transcript.push(TranscriptItem::Notice {
                    mark: Mark::Back,
                    text: rewound(turn, restored.len(), &kept),
                });
            }
            Event::SessionCompacted { .. } => {
                self.transcript
                    .push(TranscriptItem::note("compacted: the model goes on from a summary"));
            }
            Event::SessionError { message, retryable, .. } => {
                self.finish_thinking();
                self.pending_approval = None;
                self.finish_turn();
                self.transcript.push(TranscriptItem::Error { message, retryable });
                self.member_state = MemberState::Idle;
            }
        }
    }

    /// Takes the question away once it is answered. The step's clock starts now: the wait was yours, not its own.
    pub fn close_approval(&mut self) {
        self.pending_approval = None;
        for item in self.transcript.iter_mut().rev() {
            if let TranscriptItem::Tool {
                started_ms,
                ended_ms: None,
                ..
            } = item
            {
                *started_ms = self.tick_ms;
                break;
            }
        }
    }

    fn finish_thinking(&mut self) {
        if let Some(TranscriptItem::Thinking { ended_ms, .. }) = self.transcript.last_mut()
            && ended_ms.is_none()
        {
            *ended_ms = Some(self.tick_ms);
        }
    }

    fn finish_turn(&mut self) {
        self.finish_thinking();
        if !self.turn_active {
            return;
        }
        let duration_ms = self
            .tick_ms
            .saturating_sub(self.turn_started_ms.unwrap_or(self.tick_ms));
        let usage = TokenUsage {
            input_tokens: self
                .usage
                .input_tokens
                .saturating_sub(self.turn_start_usage.input_tokens),
            output_tokens: self
                .usage
                .output_tokens
                .saturating_sub(self.turn_start_usage.output_tokens),
            cache_read_tokens: self
                .usage
                .cache_read_tokens
                .saturating_sub(self.turn_start_usage.cache_read_tokens),
        };
        let cost_micros = ((self.cost_usd - self.turn_start_cost).max(0.0) * 1_000_000.0).round() as u64;
        self.transcript.push(TranscriptItem::TurnEnd {
            at: short_time(self.tick_ms),
            duration_ms,
            usage,
            cost_micros,
        });
        self.turn_active = false;
        self.turn_started_ms = None;
    }

    /// Clears transcript metrics and replays an ordered list of stored session events.
    pub fn replace_transcript(&mut self, session_id: String, events: Vec<Event>) {
        let fresh_current = self.open_sessions.len() == 1
            && self.open_sessions[0].id.is_empty()
            && self.transcript.is_empty()
            && self.session_title == "new session";
        self.transcript.clear();
        self.rewind_points.clear();
        self.pending_approval = None;
        self.turn_active = false;
        self.turn_started_ms = None;
        self.usage = ez_protocol::TokenUsage {
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
        };
        self.cost_usd = 0.0;
        self.session_title = session_id.clone();
        self.scroll = 0;
        for event in events {
            self.apply_event(event);
        }
        if let Some(index) = self.open_sessions.iter().position(|open| open.id == session_id) {
            self.current_tab = index;
        } else if fresh_current {
            self.current_tab = 0;
            self.open_sessions[0] = crate::store::OpenSession {
                id: session_id,
                title: self.session_title.clone(),
            };
        } else {
            self.open_sessions.push(crate::store::OpenSession {
                id: session_id,
                title: self.session_title.clone(),
            });
            self.current_tab = self.open_sessions.len().saturating_sub(1);
        }
        if let Some(open) = self.open_sessions.get_mut(self.current_tab) {
            open.title = self.session_title.clone();
        }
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

fn short_time(tick_ms: u64) -> String {
    let total = tick_ms / 1000;
    format!("{:02}:{:02}", total / 60, total % 60)
}
