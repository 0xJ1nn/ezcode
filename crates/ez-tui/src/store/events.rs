//! Folds `ez-protocol` events into the session they belong to.

use ez_client::reading::{read_todo, subject};
use ez_models::switch_model;
use ez_protocol::{Event, MemberState, ModelList, PendingApproval, SessionAction, TokenUsage, ToolResult};

use crate::kit::{tilde, time_of_day};
use crate::store::view::UNTITLED;
use crate::store::{AppState, Mark, Screen, SessionView, TranscriptItem};

/// What a session needs to know of the rest of the app to take in an event.
#[derive(Clone, Copy)]
pub struct Now<'a> {
    /// The app's clock.
    pub tick_ms: u64,
    /// The time of day, or nothing when it is not known.
    pub at: &'a str,
    /// Prices.
    pub catalog: &'a ModelList,
}

impl AppState {
    /// Hands an event to the session it belongs to. An event of a session that is not open is dropped.
    pub fn apply_event(&mut self, event: Event) {
        let at = time_of_day(self.now_unix, self.utc_offset);
        let now = Now {
            tick_ms: self.tick_ms,
            at: &at,
            catalog: &self.catalog,
        };
        if event.session_id() == self.view.id {
            let files = matches!(event, Event::FilesChanged { .. });
            self.view.apply(event, now);
            if files && self.screen == Screen::Diff {
                self.tell(SessionAction::ListChanges);
            }
            return;
        }
        let hidden = self.tabs.hidden_mut().find(|view| view.id == event.session_id());
        if let Some(view) = hidden {
            let was_busy = view.is_busy();
            view.apply(event, now);
            view.done_unseen |= was_busy && !view.is_busy();
        }
    }
}

struct FinishedTurn {
    duration_ms: u64,
    usage: TokenUsage,
    cost_micros: u64,
    context_tokens: u64,
    unpriced: bool,
}

impl SessionView {
    /// Folds one event into the session.
    pub fn apply(&mut self, event: Event, now: Now<'_>) {
        match event {
            Event::SessionStarted { cwd, model, .. } => {
                self.cwd = tilde(&cwd);
                self.model = model;
            }
            Event::MessageUser { message_id, text, .. } => {
                let steer = self.turn_active;
                if let Some(sent) = self.steering.iter().position(|note| *note == text) {
                    self.steering.remove(sent);
                }
                if !self.turn_active {
                    self.turn_active = true;
                    self.turn_unpriced = false;
                    self.turn_started_ms = Some(now.tick_ms);
                    self.turn_start_usage = self.usage;
                    self.turn_start_cost = self.cost_usd;
                }
                if self.title == UNTITLED {
                    self.title = text.lines().next().unwrap_or("session").chars().take(36).collect();
                }
                self.transcript.push(TranscriptItem::User {
                    id: message_id,
                    at: now.at.to_owned(),
                    text,
                    steer,
                });
            }
            Event::ThinkingDelta { text, .. } => {
                self.speed.add(&text, now.tick_ms);
                if let Some(TranscriptItem::Thinking {
                    text: buf, ended_ms, ..
                }) = self.transcript.last_mut()
                {
                    buf.push_str(&text);
                    *ended_ms = None;
                } else {
                    self.finish_thinking(now.tick_ms);
                    self.transcript.push(TranscriptItem::Thinking {
                        at: now.at.to_owned(),
                        text,
                        started_ms: now.tick_ms,
                        ended_ms: None,
                        open: false,
                    });
                }
            }
            Event::MessageDelta { text, .. } => {
                self.speed.add(&text, now.tick_ms);
                self.finish_thinking(now.tick_ms);
                if let Some(TranscriptItem::Reply { text: buf, .. }) = self.transcript.last_mut() {
                    buf.push_str(&text);
                } else {
                    self.transcript.push(TranscriptItem::Reply {
                        at: now.at.to_owned(),
                        text,
                    });
                }
            }
            Event::MessageDone { usage, truncated, .. } => {
                self.finish_thinking(now.tick_ms);
                self.usage.input_tokens = self.usage.input_tokens.saturating_add(usage.input_tokens);
                self.usage.output_tokens = self.usage.output_tokens.saturating_add(usage.output_tokens);
                self.usage.cache_read_tokens = self.usage.cache_read_tokens.saturating_add(usage.cache_read_tokens);
                self.usage.cache_write_tokens = self.usage.cache_write_tokens.saturating_add(usage.cache_write_tokens);
                self.context_tokens = usage.input_tokens + usage.cache_read_tokens + usage.output_tokens;
                match now.catalog.get(&self.model).and_then(|entry| entry.cost_usd(usage)) {
                    Some(cost) => self.cost_usd += cost,
                    None => {
                        self.unpriced = true;
                        self.turn_unpriced = true;
                    }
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
                    self.finish_thinking(now.tick_ms);
                }
                if state == MemberState::Idle {
                    // What the turn did not read comes back as a message of its own.
                    self.steering.clear();
                    self.pending_approval = None;
                    self.finish_turn(now);
                }
            }
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                self.finish_thinking(now.tick_ms);
                if name == "todo"
                    && let Some(todo) = read_todo(&input)
                {
                    self.todo_lists.push((call_id.clone(), todo.clone()));
                    self.todo = todo;
                }
                self.transcript.push(TranscriptItem::Tool {
                    call_id,
                    arg: subject(&name, &input),
                    name,
                    output: None,
                    failed: false,
                    started_ms: now.tick_ms,
                    ended_ms: None,
                    open: false,
                });
            }
            Event::ToolResultEvent { call_id, result, .. } => {
                let (text, failed) = match result {
                    ToolResult::Ok { output } => (ez_client::reading::output(&output), false),
                    ToolResult::Pictures { text, .. } => (ez_client::reading::output(&text.into()), false),
                    ToolResult::Error { message } => (message, true),
                };
                let now = now.tick_ms;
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
            Event::CodeErrors { errors, more, .. } => {
                if let Some(first) = errors.first() {
                    let count = errors.len() as u64 + more;
                    let message = first.message.lines().next().unwrap_or_default();
                    self.transcript.push(TranscriptItem::note(format!(
                        "{count} error{} in the code · {}:{} {message}",
                        if count == 1 { "" } else { "s" },
                        first.path,
                        first.line
                    )));
                }
            }
            Event::SessionRetrying {
                message,
                attempt,
                wait_ms,
                ..
            } => {
                self.finish_thinking(now.tick_ms);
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
                    self.drawn.clear();
                    self.context_from = self.context_from.min(at);
                }
                self.reconcile_after_rewind();
                self.transcript.push(TranscriptItem::Notice {
                    mark: Mark::Back,
                    text: rewound(turn, restored.len(), &kept),
                    summary_tokens: 0,
                });
            }
            Event::FilesChanged { files, .. } => self.files = files,
            Event::ReplyKept { .. } => {}
            Event::ModelSwitched { model, .. } => {
                let from = self.switched_from.take().unwrap_or_else(|| self.model.clone());
                let notice = switch_model(&from, &model, self.usage.cache_read_tokens);
                self.model = model;
                // Before the first message there is no conversation for the switch to be a part of.
                if !self.transcript.is_empty() {
                    self.transcript.push(TranscriptItem::Notice {
                        mark: Mark::Switch,
                        text: notice.message,
                        summary_tokens: 0,
                    });
                }
            }
            Event::SessionCompacted { summary, .. } => {
                let tokens = (summary.len() as u64).div_ceil(4);
                self.context_summary_tokens = tokens;
                self.context_tokens = tokens;
                self.context_from = self.transcript.len();
                self.transcript.push(TranscriptItem::Notice {
                    mark: Mark::Note,
                    text: "compacted: the model goes on from a summary".to_owned(),
                    summary_tokens: tokens,
                });
            }
            Event::SessionError { message, retryable, .. } => {
                self.finish_thinking(now.tick_ms);
                self.pending_approval = None;
                self.finish_failed_turn(now);
                self.key_error = false;
                self.transcript.push(TranscriptItem::Error { message, retryable });
                self.member_state = MemberState::Idle;
            }
        }
    }

    /// Takes the question away once it is answered. The step's clock starts now: the wait was yours, not its own.
    pub fn close_approval(&mut self, tick_ms: u64) -> Option<PendingApproval> {
        let asked = self.pending_approval.take()?;
        for item in self.transcript.iter_mut().rev() {
            if let TranscriptItem::Tool {
                started_ms,
                ended_ms: None,
                ..
            } = item
            {
                *started_ms = tick_ms;
                break;
            }
        }
        Some(asked)
    }

    fn finish_thinking(&mut self, tick_ms: u64) {
        if let Some(TranscriptItem::Thinking { ended_ms, .. }) = self.transcript.last_mut()
            && ended_ms.is_none()
        {
            *ended_ms = Some(tick_ms);
        }
    }

    fn finish_turn(&mut self, now: Now<'_>) {
        let Some(end) = self.take_turn(now) else {
            return;
        };
        self.transcript.push(TranscriptItem::TurnEnd {
            at: now.at.to_owned(),
            duration_ms: end.duration_ms,
            usage: end.usage,
            cost_micros: end.cost_micros,
            context_tokens: end.context_tokens,
            unpriced: end.unpriced,
            failed: false,
        });
    }

    fn finish_failed_turn(&mut self, now: Now<'_>) {
        let Some(end) = self.take_turn(now) else {
            return;
        };
        self.transcript.push(TranscriptItem::TurnEnd {
            at: now.at.to_owned(),
            duration_ms: end.duration_ms,
            usage: end.usage,
            cost_micros: end.cost_micros,
            context_tokens: end.context_tokens,
            unpriced: end.unpriced,
            failed: true,
        });
    }

    fn take_turn(&mut self, now: Now<'_>) -> Option<FinishedTurn> {
        self.finish_thinking(now.tick_ms);
        if !self.turn_active {
            return None;
        }
        let duration_ms = self.turn_ms(now.tick_ms);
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
            cache_write_tokens: self
                .usage
                .cache_write_tokens
                .saturating_sub(self.turn_start_usage.cache_write_tokens),
        };
        let end = FinishedTurn {
            duration_ms,
            usage,
            cost_micros: ((self.cost_usd - self.turn_start_cost).max(0.0) * 1_000_000.0).round() as u64,
            context_tokens: self.context_tokens,
            unpriced: self.turn_unpriced,
        };
        self.turn_unpriced = false;
        self.turn_active = false;
        self.turn_started_ms = None;
        self.turn_ran_ms = 0;
        Some(end)
    }

    /// How long the active turn has run, also before this window came to it.
    pub fn turn_ms(&self, tick_ms: u64) -> u64 {
        let here = tick_ms.saturating_sub(self.turn_started_ms.unwrap_or(tick_ms));
        self.turn_ran_ms + here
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
