//! The moment after the model changed code, when a language server says what is wrong with it.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use ez_models::Message;
use ez_protocol::{CodeError, Event, ToolResult};
use tokio_util::sync::CancellationToken;

use crate::permissions::real_path_of;
use crate::session::Session;

/// How many errors the model reads after one step. It can run the compiler for the rest.
const MOST_ERRORS: usize = 20;
/// How many letters of one error it reads.
const LONGEST_ERROR: usize = 1_000;

/// Errors that are still being looked for.
pub type Checking<'a> = Pin<Box<dyn Future<Output = Vec<CodeError>> + Send + 'a>>;

/// Looks for errors in code. What goes wrong with that it tells the user itself.
pub trait CodeChecks: Send + Sync {
    /// The model reads this file, so whoever checks its language can get ready.
    fn opened(&self, file: &Path);
    /// A command changed, made or deleted these files.
    fn touched(&self, files: Vec<PathBuf>);
    /// Looks for errors now that the model changed these files, and waits for what is found, theirs first.
    /// Dropping it stops the wait.
    fn check<'a>(&'a self, changed: &'a [PathBuf]) -> Checking<'a>;
}

/// Who checks the code of a session, and what there is to check.
#[derive(Default)]
pub(crate) struct Checked {
    pub(crate) by: Option<Arc<dyn CodeChecks>>,
    /// The files the calls of this step changed, each with its call.
    changed: Vec<(String, PathBuf)>,
}

impl Session {
    /// Has code checked after each change from the next turn on.
    pub fn set_code_checks(&mut self, checks: Option<Arc<dyn CodeChecks>>) {
        self.checked.by = checks;
    }

    /// Notes a file that a call changed.
    pub(crate) fn note_edit(&mut self, call_id: &str, file: &Path) {
        if self.checked.by.is_some() {
            self.checked.changed.push((call_id.to_owned(), file.to_path_buf()));
        }
    }

    /// Lets the checks get ready for a file the model reads.
    pub(crate) fn note_read(&self, path: &str) {
        if let Some(checks) = &self.checked.by
            && let Some(file) = real_path_of(&self.cwd, path)
            && file.starts_with(&self.cwd)
        {
            checks.opened(&file);
        }
    }

    /// Has the files checked that the calls of this step changed, and puts the errors to the last of these calls.
    pub(crate) async fn check_code(&mut self, cancel: &CancellationToken) {
        let changed = std::mem::take(&mut self.checked.changed);
        let (Some(checks), Some((call_id, _))) = (self.checked.by.clone(), changed.last()) else {
            return;
        };
        let mut files: Vec<PathBuf> = changed.iter().map(|(_, file)| file.clone()).collect();
        files.sort();
        files.dedup();
        let mut errors = tokio::select! {
            biased;
            () = cancel.cancelled() => return,
            errors = checks.check(&files) => errors,
        };
        if errors.is_empty() {
            return;
        }
        let more = errors.len().saturating_sub(MOST_ERRORS) as u64;
        errors.truncate(MOST_ERRORS);
        for error in &mut errors {
            if let Some((end, _)) = error.message.char_indices().nth(LONGEST_ERROR) {
                error.message.truncate(end);
                error.message.push('…');
            }
        }
        add_errors(&mut self.messages, call_id, &errors, more);
        self.emit(Event::CodeErrors {
            session_id: self.id.clone(),
            call_id: call_id.clone(),
            errors,
            more,
        });
    }
}

/// Adds the errors to what the model reads as the result of a call.
pub(crate) fn add_errors(messages: &mut [Message], id: &str, errors: &[CodeError], more: u64) {
    let result = messages.iter_mut().rev().find_map(|message| match message {
        Message::Tool { call_id, result } if call_id == id => Some(result),
        Message::System { .. }
        | Message::User { .. }
        | Message::Image(_)
        | Message::Model { .. }
        | Message::Tool { .. } => None,
    });
    let Some(ToolResult::Ok { output }) = result else {
        return;
    };
    let mut text = output.as_str().map_or_else(|| output.to_string(), str::to_owned);
    text.push_str("\n\nA language server finds errors in the code as it is now:");
    for error in errors {
        text.push_str(&format!(
            "\n{}:{}:{}: {}",
            error.path, error.line, error.column, error.message
        ));
    }
    if more > 0 {
        text.push_str(&format!("\nand {more} more"));
    }
    *output = text.into();
}
