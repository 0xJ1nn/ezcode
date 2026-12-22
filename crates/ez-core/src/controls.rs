//! What can change while a turn runs: the permission rules, and notes for the model.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::config::{PermissionMode, PermissionRules};

/// A handle on a session that keeps working while the session is busy with a turn.
#[derive(Debug, Clone, Default)]
pub struct Controls {
    rules: Arc<Mutex<PermissionRules>>,
    notes: Arc<Mutex<VecDeque<String>>>,
}

impl Controls {
    /// Starts from the rules in the config.
    pub fn new(rules: PermissionRules) -> Self {
        Self {
            rules: Arc::new(Mutex::new(rules)),
            notes: Arc::default(),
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

    /// Allows a pattern for the rest of the session.
    pub fn allow(&self, pattern: String) {
        lock(&self.rules).allow.push(pattern);
    }

    /// Leaves a note the model reads before its next reply in this turn.
    pub fn steer(&self, text: impl Into<String>) {
        lock(&self.notes).push_back(text.into());
    }

    pub(crate) fn take_notes(&self) -> Vec<String> {
        lock(&self.notes).drain(..).collect()
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
