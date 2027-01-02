//! Background shell jobs: start commands that outlive one tool call, inspect their output, and stop them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ez_sandbox::Proxy;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::command_run::{DRAIN, Job, with_note};
use crate::command_session::Session;
use crate::exit::Exit;
use crate::shell_output;
use crate::terminal_text::TerminalText;

/// Default milliseconds to wait for early output or quick completion when starting a background job.
pub(crate) const DEFAULT_WAIT_MS: u64 = 1_000;
/// Maximum milliseconds `wait_ms` may ask to wait before returning a background job handle.
pub(crate) const MAX_WAIT_MS: u64 = 30_000;
/// Default number of trailing lines returned by `jobs output` when no `tail_lines` is passed.
const DEFAULT_TAIL_LINES: usize = 200;

/// Live status of one background command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobState {
    /// Still executing.
    Running,
    /// Finished with an exit status.
    Exited(Exit),
    /// Stopped via `jobs stop` or session shutdown.
    Stopped,
}

impl JobState {
    fn label(self) -> String {
        match self {
            Self::Running => "running".to_owned(),
            Self::Exited(exit) => exit.note().unwrap_or_else(|| "exited (0)".to_owned()),
            Self::Stopped => "stopped".to_owned(),
        }
    }
}

struct JobEntry {
    command: String,
    persistent: bool,
    output: Arc<Mutex<TerminalText>>,
    state: watch::Receiver<JobState>,
    stop: CancellationToken,
    started_at: Instant,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    jobs: BTreeMap<String, JobEntry>,
}

/// Holds background shell jobs belonging to a session.
#[derive(Clone, Default)]
pub struct JobStore(Arc<Mutex<Inner>>);

impl std::fmt::Debug for JobStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.0.lock().unwrap_or_else(PoisonError::into_inner).jobs.len();
        f.debug_struct("JobStore").field("jobs", &count).finish()
    }
}

impl JobStore {
    /// Starts a command in the background, waiting up to `wait` for early output or completion.
    pub(crate) async fn start(
        &self,
        job: Job<'_>,
        proxy: Option<Proxy>,
        wait: Duration,
        persistent: bool,
        cancel: &CancellationToken,
    ) -> Result<String, String> {
        let command = job.command.to_owned();
        let session = Session::start(job).await?;
        let output = Arc::clone(&session.output);
        let stop = CancellationToken::new();
        let (tx, mut rx) = watch::channel(JobState::Running);
        let id = self.insert(command, persistent, Arc::clone(&output), rx.clone(), stop.clone());
        tokio::spawn(run_background(session, proxy, stop, tx));
        if !wait.is_zero() {
            let sleep = tokio::time::sleep(wait);
            tokio::pin!(sleep);
            loop {
                if *rx.borrow() != JobState::Running {
                    break;
                }
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => break,
                    () = &mut sleep => break,
                    changed = rx.changed() => {
                        if changed.is_err() {
                            break;
                        }
                    }
                }
            }
        }
        let state = *rx.borrow();
        let raw = output.lock().unwrap_or_else(PoisonError::into_inner).text();
        let trimmed = shell_output::trim_for_model(raw).await;
        match state {
            JobState::Running => {
                let header =
                    format!("[background job {id} running; use `jobs` with action `output` or `stop` and id `{id}`]");
                Ok(if trimmed.is_empty() {
                    header
                } else {
                    with_note(&trimmed, &header)
                })
            }
            JobState::Exited(exit) => Ok(match exit.note() {
                Some(note) => with_note(&trimmed, &note),
                None => trimmed,
            }),
            JobState::Stopped => Ok(with_note(&trimmed, "[stopped]")),
        }
    }

    fn insert(
        &self,
        command: String,
        persistent: bool,
        output: Arc<Mutex<TerminalText>>,
        state: watch::Receiver<JobState>,
        stop: CancellationToken,
    ) -> String {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        inner.next_id += 1;
        let id = format!("j-{}", inner.next_id);
        inner.jobs.insert(
            id.clone(),
            JobEntry {
                command,
                persistent,
                output,
                state,
                stop,
                started_at: Instant::now(),
            },
        );
        id
    }

    /// Lists every background job with its id, status, age, and command.
    pub fn list(&self) -> String {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.jobs.is_empty() {
            return "no background jobs".to_owned();
        }
        inner
            .jobs
            .iter()
            .map(|(id, entry)| {
                let state = entry.state.borrow().label();
                let secs = entry.started_at.elapsed().as_secs();
                let kind = if entry.persistent { "persistent" } else { "session" };
                format!("{id}\t{state}\t{kind}\t{secs}s\t{}", entry.command)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Returns recent output and current status for one background job.
    pub async fn output(&self, id: &str, tail_lines: Option<usize>) -> Result<String, String> {
        let (output, state) = {
            let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = inner.jobs.get(id).ok_or_else(|| format!("no background job `{id}`"))?;
            (Arc::clone(&entry.output), *entry.state.borrow())
        };
        let raw = output.lock().unwrap_or_else(PoisonError::into_inner).text();
        let take = tail_lines.unwrap_or(DEFAULT_TAIL_LINES);
        let lines: Vec<&str> = raw.lines().collect();
        let slice = if take == 0 || lines.len() <= take {
            raw
        } else {
            let start = lines.len().saturating_sub(take);
            lines[start..].join("\n")
        };
        let trimmed = shell_output::trim_for_model(slice).await;
        Ok(with_note(&trimmed, &format!("[job {id}: {}]", state.label())))
    }

    /// Stops one running background job and waits briefly for it to exit.
    pub async fn stop(&self, id: &str) -> Result<String, String> {
        let (stop, mut rx) = {
            let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = inner.jobs.get(id).ok_or_else(|| format!("no background job `{id}`"))?;
            (entry.stop.clone(), entry.state.clone())
        };
        if *rx.borrow() != JobState::Running {
            return Ok(format!("job `{id}` already {}", rx.borrow().label()));
        }
        stop.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while *rx.borrow() == JobState::Running {
                if rx.changed().await.is_err() {
                    break;
                }
            }
        })
        .await;
        Ok(format!("stopped job `{id}` ({})", rx.borrow().label()))
    }

    /// Stops all non-persistent background jobs (called when a session ends).
    pub fn stop_ephemeral(&self) {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in inner.jobs.values() {
            if !entry.persistent {
                entry.stop.cancel();
            }
        }
    }
}

/// Drives one background command to completion or cancellation while keeping its sandbox proxy alive.
async fn run_background(
    mut session: Session,
    _proxy: Option<Proxy>,
    stop: CancellationToken,
    state: watch::Sender<JobState>,
) {
    let ended = tokio::select! {
        biased;
        () = stop.cancelled() => {
            session.end().await;
            JobState::Stopped
        }
        exit = &mut session.status => JobState::Exited(exit.unwrap_or(Exit::Unknown)),
    };
    let _ = tokio::time::timeout(DRAIN, &mut session.reader).await;
    let _ = state.send(ended);
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use ez_protocol::Environment;
    use tokio_util::sync::CancellationToken;

    use super::JobStore;
    use crate::command_run::Job;

    #[tokio::test]
    async fn starts_inspects_and_stops_a_background_job() -> Result<(), String> {
        let store = JobStore::default();
        let env = Environment::current();
        let job = Job {
            cwd: Path::new("."),
            command: "echo ready; sleep 30",
            env: &env,
            fence: None,
            sites: None,
        };
        let started = store
            .start(job, None, Duration::from_millis(300), false, &CancellationToken::new())
            .await?;
        assert!(started.contains("background job j-1 running"), "{started}");
        assert!(store.list().contains("j-1\trunning"), "{}", store.list());
        let out = store.output("j-1", Some(20)).await?;
        assert!(out.contains("ready"), "{out}");
        let stopped = store.stop("j-1").await?;
        assert!(stopped.contains("stopped job `j-1`"), "{stopped}");
        Ok(())
    }
}
