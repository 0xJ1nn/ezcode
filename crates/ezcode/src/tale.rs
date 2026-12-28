//! One session as the window knows it: its events, folded into the parts of a conversation.

use ez_client::reading::{output, subject};
use ez_protocol::{
    CodeError, ErrorCause, Event, MemberState, ModelId, PendingApproval, PermissionMode, Standing, ToolResult,
};
use serde_json::Value;

use crate::diff::Diff;
use crate::facts::Facts;
use crate::session::{Ask, Changed, Kind, Outcome, Part, Seconds, Sign, Step, Trouble};
use crate::times::span;
use crate::words::blocks;

/// Everything the window keeps of a session that is open.
#[derive(Debug, Clone, Default)]
pub struct Tale {
    /// The conversation.
    pub talk: Vec<Part>,
    /// The question it waits on.
    pub ask: Option<Ask>,
    /// Since when it works, while it does.
    pub since: Option<Seconds>,
    /// Its model, once it has said so.
    pub model: Option<ModelId>,
    /// What it may do without asking.
    pub mode: Option<PermissionMode>,
    /// What is written for it and not sent.
    pub draft: String,
    /// What the cards beside the conversation show.
    pub facts: Facts,
    /// The branch the session works on, in a project under git.
    pub branch: Option<String>,
    /// What changed in each file, once that was asked for.
    pub diffs: Vec<Diff>,
    /// The answer that is being written, as it comes.
    writes: Option<String>,
    /// Whether the answer has grown since it was last read.
    grew: bool,
}

impl Tale {
    /// Whether nothing has been said yet.
    pub fn is_new(&self) -> bool {
        self.talk.is_empty()
    }

    /// Opens a saved session from all its events so far.
    pub fn replay(&mut self, events: Vec<Event>, standing: Standing, now: Seconds) {
        *self = Self::default();
        for event in events {
            self.apply(event, None);
        }
        self.read_answer();
        self.since = standing.turn_ms.map(|ms| now - (ms / 1000) as Seconds);
        if self.since.is_none() {
            self.end_steps(None);
        }
        self.ask = standing.ask.map(ask);
        self.mode = Some(standing.mode);
        self.draft = standing.draft;
        for words in standing.queue {
            self.talk.push(sent(words, LATER));
        }
    }

    /// Takes in what happened. Without the time it happened at, as in a saved session, no step says how long it took.
    pub fn apply(&mut self, event: Event, now: Option<Seconds>) {
        self.facts.apply(&event);
        match event {
            Event::SessionStarted { model, .. } => self.model = Some(model),
            Event::ModelSwitched { model, .. } => {
                if !self.is_new() {
                    self.mark(Sign::Model, format!("Goes on with {}", model.id));
                }
                self.model = Some(model);
            }
            Event::MessageUser { message_id, text, .. } => self.heard(message_id, text, now),
            Event::MessageDelta { text, .. } => {
                if self.writes.is_none() {
                    self.end_steps(now);
                    self.put(Part::Answer(Vec::new()));
                }
                self.writes.get_or_insert_default().push_str(&text);
                self.grew = true;
            }
            Event::MessageDone { truncated, .. } => {
                self.close_answer();
                if truncated {
                    self.note("The answer was cut off: it reached the longest one this model can give.".to_owned());
                }
            }
            Event::ToolCall {
                call_id, name, input, ..
            } => {
                self.close_answer();
                self.begin_step(call_id, &name, &input, now);
            }
            Event::ToolResultEvent { call_id, result, .. } => self.end_step(&call_id, result, now),
            Event::Status { state, .. } => {
                if state == MemberState::Idle {
                    self.rest(now);
                }
            }
            Event::SessionError {
                message,
                retryable,
                cause,
                ..
            } => {
                self.rest(now);
                let provider = self.model.as_ref().map(|model| model.provider.clone());
                self.put(Part::Trouble(Trouble {
                    words: message,
                    cause,
                    provider,
                    again: retryable,
                }));
            }
            Event::SessionRetrying { message, wait_ms, .. } => {
                self.note(format!("{message} It tries again in {} s.", wait_ms / 1000));
            }
            Event::ModelSteppedIn { model, reason, .. } => {
                self.mark(Sign::Model, format!("{reason} · {model} steps in"));
            }
            Event::TurnStopped { .. } => {
                self.rest(now);
                self.mark(Sign::Stop, "Stopped".to_owned());
            }
            Event::SessionRewound { message_id, .. } => {
                let gone = |part: &Part| matches!(part, Part::You { id, .. } if *id == message_id);
                if let Some(at) = self.talk.iter().position(gone) {
                    self.talk.truncate(at);
                }
                self.mark(Sign::Back, "Went back to here".to_owned());
            }
            Event::SessionCompacted { .. } => {
                self.mark(Sign::Summary, "What came before was summarized to make room".to_owned());
            }
            Event::FilesChanged { files, .. } => {
                let files = files.into_iter().map(|file| Changed {
                    path: file.path,
                    added: file.added as u32,
                    removed: file.removed as u32,
                });
                self.changed(files.collect());
            }
            Event::CodeErrors { errors, more, .. } => self.errors_in_code(&errors, more),
            Event::PlanChanged { .. } | Event::ThinkingDelta { .. } | Event::ReplyKept { .. } => {}
        }
    }

    /// Reads the answer again when it has grown. Once for all that came at one time, however many pieces that was.
    pub fn read_answer(&mut self) {
        if !std::mem::take(&mut self.grew) {
            return;
        }
        let last = self.talk.iter_mut().rev().find_map(|part| match part {
            Part::Answer(blocks) => Some(blocks),
            _ => None,
        });
        if let (Some(answer), Some(text)) = (last, &self.writes) {
            *answer = blocks(text);
        }
    }

    /// A message was written here and is on its way. Returns its place.
    pub fn send(&mut self, words: String, note: &'static str) -> usize {
        self.talk.push(sent(words, note));
        self.talk.len() - 1
    }

    /// Something else was wanted instead of what the session asked for. Returns its place.
    pub fn instead(&mut self, words: String) -> usize {
        self.ask = None;
        let at = self.end();
        self.talk.insert(
            at,
            Part::You {
                words,
                note: None,
                id: String::new(),
            },
        );
        at
    }

    /// Takes back a message that could not be sent.
    pub fn give_back(&mut self, words: &str) {
        if let Some(at) = self.waiting(words) {
            self.talk.remove(at);
        }
    }

    /// Someone asks something.
    pub fn asks(&mut self, question: PendingApproval) {
        self.ask = Some(ask(question));
    }

    /// Says what went wrong, and whether it can be tried again.
    pub fn fail(&mut self, words: String, again: bool) {
        self.put(Part::Trouble(Trouble {
            words,
            cause: ErrorCause::Other,
            provider: None,
            again,
        }));
    }

    /// Says how many errors a language server sees after a change, and the first of them.
    fn errors_in_code(&mut self, errors: &[CodeError], more: u64) {
        let Some(first) = errors.first() else { return };
        let count = errors.len() as u64 + more;
        let many = if count == 1 { "" } else { "s" };
        let message = first.message.lines().next().unwrap_or_default();
        self.note(format!(
            "{count} error{many} in the code · {}:{} {message}",
            first.path, first.line
        ));
    }

    /// Says something about the session itself.
    pub fn note(&mut self, words: String) {
        self.put(Part::Note(None, words));
    }

    fn mark(&mut self, sign: Sign, words: String) {
        self.put(Part::Note(Some(sign), words));
    }

    /// Where the next part goes: under all that happened, above the messages that wait to be read.
    fn end(&self) -> usize {
        let waits = |part: &Part| matches!(part, Part::You { note: Some(_), .. });
        self.talk.iter().position(waits).unwrap_or(self.talk.len())
    }

    fn put(&mut self, part: Part) {
        self.talk.insert(self.end(), part);
    }

    fn waiting(&self, sent: &str) -> Option<usize> {
        let same = |part: &Part| matches!(part, Part::You { words, note: Some(_), .. } if words == sent);
        self.talk.iter().position(same)
    }

    /// The session has read a message: one that waited moves to where it was read.
    fn heard(&mut self, id: String, words: String, now: Option<Seconds>) {
        self.close_answer();
        if let Some(at) = self.waiting(&words) {
            self.talk.remove(at);
        }
        self.end_steps(now);
        self.put(Part::You { words, note: None, id });
        self.since = self.since.or(now);
    }

    fn close_answer(&mut self) {
        self.read_answer();
        self.writes = None;
    }

    /// The turn is over.
    fn rest(&mut self, now: Option<Seconds>) {
        self.close_answer();
        self.end_steps(now);
        self.since = None;
        self.ask = None;
    }

    fn begin_step(&mut self, call: String, name: &str, input: &Value, now: Option<Seconds>) {
        let (kind, what) = what(name);
        let step = Step {
            kind,
            call,
            what: what.to_owned(),
            more: subject(name, input),
            took: String::new(),
            outcome: Outcome::Running(now),
        };
        let end = self.end();
        if let Some(Part::Steps { steps, took: None, .. }) = self.talk[..end].last_mut() {
            steps.push(step);
            return;
        }
        self.put(Part::Steps {
            took: None,
            since: now,
            steps: vec![step],
            open: true,
        });
    }

    fn end_step(&mut self, id: &str, result: ToolResult, now: Option<Seconds>) {
        let all = self.talk.iter_mut().rev().filter_map(|part| match part {
            Part::Steps { steps, .. } => Some(steps),
            _ => None,
        });
        let Some(step) = all.flatten().find(|step| step.call == id) else {
            return;
        };
        if let (Outcome::Running(Some(since)), Some(now)) = (&step.outcome, now) {
            step.took = span(now - since);
        }
        let said = match result {
            ToolResult::Ok { output } => output,
            ToolResult::Pictures { text, .. } => text.into(),
            ToolResult::Error { message } => {
                step.outcome = Outcome::Failed {
                    what: "Failed".to_owned(),
                    why: message,
                };
                return;
            }
        };
        if step.more.is_empty() {
            step.more = output(&said).lines().next().unwrap_or_default().to_owned();
        }
        step.outcome = Outcome::Plain;
    }

    /// Closes the steps that go on, and says how long they took.
    fn end_steps(&mut self, now: Option<Seconds>) {
        for part in self.talk.iter_mut().rev() {
            let Part::Steps { took, since, steps, .. } = part else {
                continue;
            };
            if took.is_some() {
                break;
            }
            let began = since.take();
            *took = Some(
                now.zip(began)
                    .map_or_else(String::new, |(now, began)| span(now - began)),
            );
            for step in steps {
                if matches!(step.outcome, Outcome::Running(_)) {
                    step.outcome = Outcome::Plain;
                }
            }
        }
    }

    /// Shows the files under all that was done, and only there.
    fn changed(&mut self, files: Vec<Changed>) {
        self.talk.retain(|part| !matches!(part, Part::Files(_)));
        if !files.is_empty() {
            self.put(Part::Files(files));
        }
    }
}

/// What stands under a message that was sent.
pub const SENT: &str = "Sent";
/// Under a message that is read while the session works.
pub const QUEUED: &str = "Will be read after this step";
/// Under a message that goes once the session has finished.
pub const LATER: &str = "Will be read when this is done";

const fn sent(words: String, note: &'static str) -> Part {
    Part::You {
        words,
        note: Some(note),
        id: String::new(),
    }
}

fn ask(pending: PendingApproval) -> Ask {
    let question = pending.question;
    let title = format!("{} {}", question.verb, question.target);
    let mut title: String = title.trim().trim_end_matches('?').to_owned();
    if let Some(first) = title.get(..1) {
        title = first.to_uppercase() + &title[1..];
    }
    Ask {
        number: pending.number,
        title: title + "?",
        detail: question.detail.join("\n"),
        always: !question.untrusted,
    }
}

/// The sign of a tool and what it did, in a word or two.
fn what(tool: &str) -> (Kind, &str) {
    match tool {
        "read" => (Kind::Read, "Read"),
        "search" => (Kind::Search, "Search"),
        "edit" => (Kind::Change, "Edit"),
        "write" => (Kind::Change, "Write"),
        "shell" => (Kind::Command, "Run"),
        "git" => (Kind::Command, "Git"),
        "web" => (Kind::Web, "Web"),
        "todo" => (Kind::Plan, "Plan"),
        "skill" => (Kind::Other, "Skill"),
        other => (Kind::Other, other),
    }
}

#[cfg(test)]
mod tests;
