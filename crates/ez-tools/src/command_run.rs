//! Runs one command, keeps what it prints, and ends it with everything it started. How a command starts
//! and ends depends on the system and is in `command_session`.

use crate::command_session::Session;
use crate::exit::Exit;
use crate::shell_output;
use crate::sites::Sites;
use crate::terminal_text::TerminalText;
use ez_protocol::Environment;
use ez_sandbox::Fence;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// The value of `AI_AGENT`, the variable by which a program learns which coding harness runs it.
pub(crate) const AI_AGENT: &str = "ezcode";

/// How long the rest of the output is read once the command has ended.
pub(crate) const DRAIN: Duration = Duration::from_millis(500);
/// How often a command that is over its time is looked at while it waits for an answer.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// What a call returns when the user stopped the turn.
const CANCELLED: &str = "the call was cancelled";

/// A command, where it runs and what holds it in.
#[derive(Clone, Copy)]
pub(crate) struct Job<'a> {
    /// The project's folder.
    pub cwd: &'a Path,
    /// The line, as the user's shell takes it.
    pub command: &'a str,
    /// The variables it starts with.
    pub env: &'a Environment,
    /// The sandbox, when it runs in one.
    pub fence: Option<&'a Fence>,
    /// Who it waits for when it wants to reach a site. That time is not its own.
    pub sites: Option<&'a Sites>,
}

/// Why the call stopped waiting for the command.
enum Ending {
    /// The command ended by itself.
    Exited(Exit),
    /// The call ran out of time.
    TimedOut,
    /// The user stopped the turn.
    Cancelled,
}

/// Runs the command in `cwd`, keeping what it printed and ending it when the call does.
pub(crate) async fn run(job: Job<'_>, timeout: Duration, cancel: &CancellationToken) -> Result<String, String> {
    let mut session = Session::start(job).await?;
    let started = Instant::now();
    let waited = || job.sites.map_or(Duration::ZERO, Sites::waited);
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);
    let ending = loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => break Ending::Cancelled,
            () = &mut deadline => {
                let left = (timeout + waited()).saturating_sub(started.elapsed());
                if left.is_zero() {
                    break Ending::TimedOut;
                }
                // While a question is open what is left does not shrink, so look again in a moment.
                deadline.as_mut().reset(tokio::time::Instant::now() + left.min(LOOK_AGAIN));
            }
            exit = &mut session.status => break Ending::Exited(exit.unwrap_or(Exit::Unknown)),
        }
    };
    if let Ending::Exited(exit) = ending {
        read_rest(&mut session.reader).await;
        let text = shell_output::trim_for_model(take(&session.output)).await;
        return Ok(match exit.note() {
            Some(note) => with_note(&text, &note),
            None => text,
        });
    }
    session.end().await;
    read_rest(&mut session.reader).await;
    if matches!(ending, Ending::Cancelled) {
        return Err(CANCELLED.to_owned());
    }
    let note = format!(
        "[timed out after {}s; pass a larger timeout_seconds to allow more time]",
        timeout.as_secs()
    );
    Err(with_note(
        &shell_output::trim_for_model(take(&session.output)).await,
        &note,
    ))
}

/// Waits for the output to end, for at most 500 ms, in case a process still holds it open.
async fn read_rest(reader: &mut oneshot::Receiver<()>) {
    let _ = tokio::time::timeout(DRAIN, &mut *reader).await;
}

/// The text the command printed so far.
fn take(output: &Mutex<TerminalText>) -> String {
    output.lock().unwrap_or_else(PoisonError::into_inner).text()
}

/// The command's output with `note` as its last line.
pub(crate) fn with_note(text: &str, note: &str) -> String {
    if text.is_empty() {
        return note.to_owned();
    }
    if text.ends_with('\n') {
        return format!("{text}{note}");
    }
    format!("{text}\n{note}")
}
