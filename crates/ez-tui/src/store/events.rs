//! Event folding reducer mapping `ez-protocol` events onto `AppState`.

use ez_protocol::{Event, MemberState, ToolResult};

use crate::store::{AppState, TranscriptItem};

impl AppState {
    /// Folds one incoming `ez-protocol` event into the transcript and header state.
    pub fn apply_event(&mut self, event: Event) {
        match event {
            Event::SessionStarted { cwd, model, .. } => {
                self.cwd = cwd;
                self.model = model;
            }
            Event::MessageUser { text, .. } => {
                if self.session_title == "new session" {
                    self.session_title = text.lines().next().unwrap_or("session").chars().take(36).collect();
                    if let Some(open) = self.open_sessions.get_mut(self.current_tab) {
                        open.title = self.session_title.clone();
                    }
                }
                let turn = self.rewind_turns.len() as u64 + 1;
                let label: String = text.lines().next().unwrap_or("turn").chars().take(40).collect();
                self.rewind_turns.push((turn, label));
                self.transcript.push(TranscriptItem::User {
                    at: short_time(self.tick_ms),
                    text,
                });
            }
            Event::ThinkingDelta { text, .. } => {
                if let Some(TranscriptItem::Thinking { text: buf, .. }) = self.transcript.last_mut() {
                    buf.push_str(&text);
                } else {
                    self.transcript.push(TranscriptItem::Thinking {
                        at: short_time(self.tick_ms),
                        text,
                    });
                }
            }
            Event::MessageDelta { text, .. } => {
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
                self.usage.input_tokens = self.usage.input_tokens.saturating_add(usage.input_tokens);
                self.usage.output_tokens = self.usage.output_tokens.saturating_add(usage.output_tokens);
                self.usage.cache_read_tokens = self.usage.cache_read_tokens.saturating_add(usage.cache_read_tokens);
                if let Some(cost) = self.catalog.get(&self.model).and_then(|m| m.cost_usd(usage)) {
                    self.cost_usd += cost;
                }
                if truncated {
                    self.transcript.push(TranscriptItem::Notice {
                        text: "reply reached token limit; partial tool calls dropped".to_owned(),
                    });
                }
            }
            Event::Status { state, .. } => self.member_state = state,
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                self.transcript.push(TranscriptItem::Tool {
                    call_id,
                    name,
                    arg: input.to_string(),
                    output: None,
                    failed: false,
                });
            }
            Event::ToolResultEvent { call_id, result, .. } => {
                let (text, failed) = match result {
                    ToolResult::Ok { output } => (output.to_string(), false),
                    ToolResult::Error { message } => (message, true),
                };
                for item in self.transcript.iter_mut().rev() {
                    if let TranscriptItem::Tool {
                        call_id: id,
                        output,
                        failed: f,
                        ..
                    } = item
                        && id == &call_id
                    {
                        *output = Some(text);
                        *f = failed;
                        break;
                    }
                }
            }
            Event::SessionError { message, retryable, .. } => {
                self.transcript.push(TranscriptItem::Error { message, retryable });
                self.member_state = MemberState::Idle;
            }
        }
    }

    /// Clears transcript metrics and replays an ordered list of stored session events.
    pub fn replace_transcript(&mut self, session_id: String, events: Vec<Event>) {
        self.transcript.clear();
        self.rewind_turns.clear();
        self.pending_approval = None;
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
        } else if self.open_sessions.len() == 1 && self.open_sessions[0].id.is_empty() {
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

fn short_time(tick_ms: u64) -> String {
    let total = tick_ms / 1000;
    format!("{:02}:{:02}", total / 60, total % 60)
}
