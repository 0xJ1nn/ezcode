//! Runs one command in PowerShell on Windows, keeping what it printed and ending its process tree.

use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ez_sandbox::Fence;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::environment::Environment;
use crate::sites::Sites;
use crate::terminal_text::TerminalText;

/// How long the rest of the output is read once the command has ended.
const DRAIN: Duration = Duration::from_millis(500);
/// What a call returns when the user stopped the turn.
const CANCELLED: &str = "the call was cancelled";

/// A command, where it runs and what holds it in.
#[derive(Clone, Copy)]
pub(crate) struct Job<'a> {
    /// The project's folder.
    pub cwd: &'a Path,
    /// The line, as PowerShell takes it.
    pub command: &'a str,
    /// The variables it starts with.
    pub env: &'a Environment,
    /// The sandbox, when it runs in one. Windows has none yet.
    pub fence: Option<&'a Fence>,
    /// Who it waits for when it wants to reach a site.
    pub sites: Option<&'a Sites>,
}

/// Why the call stopped waiting for the command.
enum Ending {
    /// The command ended by itself.
    Exited(std::io::Result<std::process::ExitStatus>),
    /// The call ran out of time.
    TimedOut,
    /// The user stopped the turn.
    Cancelled,
}

/// Runs the command in `cwd`, keeping what it printed and ending its process tree when the call does.
pub(crate) async fn run(job: Job<'_>, timeout: Duration, cancel: &CancellationToken) -> Result<String, String> {
    if job.fence.is_some() {
        return Err("there is no sandbox on this system".to_owned());
    }
    let _ = job.sites;
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_owned());
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(job.command);
    cmd.current_dir(job.cwd);
    cmd.env_clear();
    for (name, value) in job.env.iter() {
        cmd.env(name, value);
    }
    cmd.env("TERM", "dumb")
        .env("PAGER", "cat")
        .env("GIT_PAGER", "cat")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|error| format!("cannot start PowerShell: {error}"))?;
    let pid = child.id();
    let output = Arc::new(Mutex::new(TerminalText::new()));
    let mut out_task = tokio::spawn(read_pipe(child.stdout.take(), Arc::clone(&output)));
    let mut err_task = tokio::spawn(read_pipe(child.stderr.take(), Arc::clone(&output)));
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);
    let ending = tokio::select! {
        biased;
        () = cancel.cancelled() => Ending::Cancelled,
        () = &mut deadline => Ending::TimedOut,
        status = child.wait() => Ending::Exited(status),
    };
    match ending {
        Ending::Exited(Ok(status)) => {
            drain(&mut out_task, &mut err_task).await;
            let text = take(&output);
            Ok(match status.code() {
                Some(0) | None => text,
                Some(code) => with_note(&text, &format!("[exit code {code}]")),
            })
        }
        Ending::Exited(Err(error)) => Err(format!("cannot wait for PowerShell: {error}")),
        Ending::TimedOut => {
            crate::win_tree::kill_tree(pid).await;
            let _ = child.start_kill();
            let _ = child.wait().await;
            drain(&mut out_task, &mut err_task).await;
            let note = format!(
                "[timed out after {}s; pass a larger timeout_seconds to allow more time]",
                timeout.as_secs()
            );
            Err(with_note(&take(&output), &note))
        }
        Ending::Cancelled => {
            crate::win_tree::kill_tree(pid).await;
            let _ = child.start_kill();
            let _ = child.wait().await;
            out_task.abort();
            err_task.abort();
            Err(CANCELLED.to_owned())
        }
    }
}

async fn read_pipe(pipe: Option<impl AsyncRead + Unpin>, output: Arc<Mutex<TerminalText>>) {
    let Some(mut pipe) = pipe else {
        return;
    };
    let mut buffer = [0u8; 8192];
    loop {
        match pipe.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(read) => output
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(&buffer[..read]),
        }
    }
}

async fn drain(out: &mut tokio::task::JoinHandle<()>, err: &mut tokio::task::JoinHandle<()>) {
    let _ = tokio::time::timeout(DRAIN, async {
        let _ = tokio::join!(&mut *out, &mut *err);
    })
    .await;
    out.abort();
    err.abort();
}

fn take(output: &Mutex<TerminalText>) -> String {
    output.lock().unwrap_or_else(PoisonError::into_inner).text()
}

fn with_note(text: &str, note: &str) -> String {
    if text.is_empty() {
        return note.to_owned();
    }
    if text.ends_with('\n') {
        return format!("{text}{note}");
    }
    format!("{text}\n{note}")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Job, run};
    use crate::environment::Environment;
    use tokio_util::sync::CancellationToken;

    fn job<'a>(env: &'a Environment, command: &'a str) -> Job<'a> {
        Job {
            cwd: std::path::Path::new("."),
            command,
            env,
            fence: None,
            sites: None,
        }
    }

    #[tokio::test]
    async fn a_command_prints_and_a_failure_names_its_code() {
        let env = Environment::current();
        let cancel = CancellationToken::new();
        let said = run(job(&env, "Write-Output hello"), Duration::from_secs(20), &cancel).await;
        assert!(said.as_ref().is_ok_and(|text| text.contains("hello")), "{said:?}");
        let failed = run(job(&env, "Write-Output oops; exit 3"), Duration::from_secs(20), &cancel).await;
        assert!(
            failed
                .as_ref()
                .is_ok_and(|text| text.contains("oops") && text.contains("[exit code 3]")),
            "{failed:?}"
        );
    }

    #[tokio::test]
    async fn a_timed_out_command_ends() {
        let env = Environment::current();
        let cancel = CancellationToken::new();
        let said = run(job(&env, "Start-Sleep -Seconds 30"), Duration::from_secs(1), &cancel).await;
        assert!(
            said.as_ref().is_err_and(|error| error.contains("timed out after 1s")),
            "{said:?}"
        );
    }
}
