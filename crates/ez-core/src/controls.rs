//! What can change while a turn runs: the permission rules, and notes for the model.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_models::Effort;
use tokio_util::sync::CancellationToken;

use crate::config::{PermissionMode, PermissionRules};
use crate::question::Question;

/// A handle on a session that keeps working while the session is busy with a turn.
#[derive(Debug, Clone, Default)]
pub struct Controls {
    rules: Arc<Mutex<PermissionRules>>,
    always: Arc<Mutex<HashSet<(String, String)>>>,
    notes: Arc<Mutex<VecDeque<String>>>,
    step: Arc<Mutex<CancellationToken>>,
    effort: Arc<Mutex<Effort>>,
}

impl Controls {
    /// Starts from the rules and the effort in the config.
    pub fn new(rules: PermissionRules, effort: Effort) -> Self {
        Self {
            rules: Arc::new(Mutex::new(rules)),
            always: Arc::default(),
            notes: Arc::default(),
            step: Arc::default(),
            effort: Arc::new(Mutex::new(effort)),
        }
    }

    /// The rules the next tool call is checked against.
    pub fn rules(&self) -> PermissionRules {
        lock(&self.rules).clone()
    }

    /// Changes the permission mode, from the next tool call on.
    pub fn set_mode(&self, mode: PermissionMode) {
        lock(&self.rules).mode = mode;
    }

    /// Turns the sandbox for commands on or off, from the next tool call on.
    pub fn set_sandbox(&self, on: bool) {
        lock(&self.rules).sandbox = on;
    }

    /// How hard the model is asked to think.
    pub fn effort(&self) -> Effort {
        *lock(&self.effort)
    }

    /// Changes how hard the model thinks, from its next step on.
    pub fn set_effort(&self, effort: Effort) {
        *lock(&self.effort) = effort;
    }

    /// Allows exactly what a question asked, until the next message from the user. It is not a
    /// pattern: a `*` in a command stays a star.
    pub fn always_allow(&self, question: &Question) {
        lock(&self.always).insert((question.verb.clone(), question.target.clone()));
    }

    /// Ends every "always": it was given for the task at hand.
    pub(crate) fn forget_always(&self) {
        lock(&self.always).clear();
    }

    /// Whether the user already said "always" to exactly this.
    pub fn always_allows(&self, question: &Question) -> bool {
        !question.untrusted && lock(&self.always).contains(&(question.verb.clone(), question.target.clone()))
    }

    /// Leaves a note the model reads before its next step in this turn.
    pub fn steer(&self, text: impl Into<String>) {
        lock(&self.notes).push_back(text.into());
    }

    /// Leaves a note and stops the step the turn is in, so the model reads it at once. What the
    /// step had done so far stays in the conversation.
    pub fn steer_now(&self, text: impl Into<String>) {
        self.steer(text);
        lock(&self.step).cancel();
    }

    /// Takes the notes no step has read. After a turn, these came too late for it.
    pub fn take_notes(&self) -> Vec<String> {
        lock(&self.notes).drain(..).collect()
    }

    /// Starts a step, which ends with the turn or when a note cannot wait.
    pub(crate) fn begin_step(&self, turn: &CancellationToken) -> CancellationToken {
        let step = turn.child_token();
        *lock(&self.step) = step.clone();
        step
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
