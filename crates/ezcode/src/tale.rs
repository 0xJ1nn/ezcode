//! One session as the window knows it: its events, folded into the parts of a conversation.

use ez_protocol::{
    CodeError, Commits, ErrorCause, Event, FileKind, MemberState, ModelId, PendingApproval, PermissionMode, Spend,
    Standing,
};

pub mod plan_mode;
mod steps;

use crate::diff::Diff;
use crate::facts::Facts;
use crate::files::{Tree, slashed};
use crate::session::{Again, Ask, Changed, Part, Seconds, Sign, Trouble};
use crate::talk::Talk;
use crate::words::blocks;

/// Everything the window keeps of a session that is open.
#[derive(Debug, Clone, Default)]
pub struct Tale {
    /// The conversation.
    pub talk: Talk,
    /// The question it waits on.
    pub ask: Option<Ask>,
    /// The wait before it asks the provider again, while it waits.
    pub again: Option<Again>,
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
    /// The commits its branch looks back on, once those were asked for.
    pub commits: Option<Commits>,
    /// What it and the last days cost, once that was asked for.
    pub spend: Option<Spend>,
    /// The files of its project, once those were asked for.
    pub tree: Tree,
    /// The changes to the open plan, while it is changed.
    pub edit: Option<plan_mode::Edit>,
    /// The accepted plan that is built now, or was built last.
    builds: Option<String>,
    /// Whether a turn runs, also in a session that is opened again.
    busy: bool,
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

    /// Opens a saved session from all its events so far. What was asked for before stays until there is a new answer.
    pub fn replay(&mut self, events: Vec<Event>, standing: Standing, now: Seconds) {
        let before = std::mem::take(self);
        *self = Self {
            branch: before.branch,
            diffs: before.diffs,
            commits: before.commits,
            spend: before.spend,
            tree: before.tree,
            ..Self::default()
        };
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
        self.talk.follow(&before.talk);
        let open = self.open_plan().map(|plan| &plan.id);
        self.edit = before.edit.filter(|edit| open == Some(&edit.id));
    }

    /// Takes in what happened. Without the time it happened at, as in a saved session, no step says how long it took.
    pub fn apply(&mut self, event: Event, now: Option<Seconds>) {
        self.facts.apply(&event);
        self.follow_plan();
        self.again = None;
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
            Event::Status {
                state: MemberState::Idle,
                ..
            } => self.rest(now),
            Event::Status { .. } => {}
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
                    wants_key: cause == ErrorCause::Key,
                    cause,
                    provider,
                    again: retryable,
                }));
            }
            Event::SessionRetrying { message, wait_ms, .. } => {
                // A wait from a saved session is long over.
                self.again = now.map(|now| self.waits(&message, wait_ms, now));
            }
            Event::ModelSteppedIn { model, reason, .. } => {
                self.mark(Sign::Model, format!("{reason} · {model} steps in"));
            }
            Event::TurnStopped { .. } => {
                self.rest(now);
                self.mark(Sign::Stop, "Stopped".to_owned());
            }
            Event::SessionRewound { message_id, .. } => {
                let gone =
                    |part: &Part| matches!(part, Part::You { id, .. } | Part::Building { id, .. } if *id == message_id);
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
                    path: slashed(&file.path),
                    added: file.added as u32,
                    removed: file.removed as u32,
                    is_new: file.kind == FileKind::Added,
                });
                self.changed(files.collect());
            }
            Event::CodeErrors { errors, more, .. } => self.errors_in_code(&errors, more),
            Event::PlanChanged {
                plan_id, plan, state, ..
            } => self.change_plan(plan_id, plan, state),
            Event::ThinkingDelta { .. } | Event::ReplyKept { .. } => {}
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

    /// Takes in the files of the project.
    pub fn fill_tree(&mut self, files: Vec<String>) {
        let changed = self.talk.iter().find_map(|part| match part {
            Part::Files(files) => Some(files.iter().map(|file| file.path.clone()).collect()),
            _ => None,
        });
        self.tree.fill(files, &changed.unwrap_or_else(Vec::new));
    }

    /// Someone asks something.
    pub fn asks(&mut self, question: PendingApproval) {
        self.ask = Some(ask(question));
    }

    /// Says that a provider has no key.
    pub fn needs_key(&mut self, provider: String, words: String) {
        self.put(Part::Trouble(Trouble {
            words,
            cause: ErrorCause::Other,
            provider: Some(provider),
            wants_key: true,
            again: true,
        }));
    }

    fn waits(&self, message: &str, wait_ms: u64, now: Seconds) -> Again {
        let wait = Seconds::try_from(wait_ms.div_ceil(1000)).unwrap_or(Seconds::MAX);
        Again {
            provider: self.model.as_ref().map(|model| model.provider.clone()),
            // A refusal gives its number. A provider that could not be reached has none.
            answered: message.contains("(HTTP "),
            wait,
            until: now.saturating_add(wait),
        }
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

    /// Puts what has become of the part at `at` where the next part goes. Without one it is new.
    fn put_again(&mut self, at: Option<usize>, part: Part) {
        let Some(at) = at else { return self.put(part) };
        let end = self.talk.carry(at, self.end());
        self.talk[end] = part;
    }

    fn waiting(&self, sent: &str) -> Option<usize> {
        let same = |part: &Part| matches!(part, Part::You { words, note: Some(_), .. } if words == sent);
        self.talk.iter().position(same)
    }

    /// The session has read a message: one that waited moves to where it was read.
    fn heard(&mut self, id: String, words: String, now: Option<Seconds>) {
        self.close_answer();
        let waited = self.waiting(&words);
        self.end_steps(now);
        let said = self.said(id, words);
        self.put_again(waited, said);
        self.busy = true;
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
        self.busy = false;
        self.since = None;
        self.ask = None;
    }

    /// Shows the files under all that was done, and only there.
    fn changed(&mut self, files: Vec<Changed>) {
        let before = self.talk.iter().position(|part| matches!(part, Part::Files(_)));
        if !files.is_empty() {
            self.put_again(before, Part::Files(files));
        } else if let Some(at) = before {
            self.talk.remove(at);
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

#[cfg(test)]
mod tests;
