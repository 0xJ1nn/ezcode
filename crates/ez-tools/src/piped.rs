//! Runs a command that reads an input and answers on its output, without a terminal.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use ez_protocol::Environment;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// How long the rest of the output is read once the command has ended. Something it left running may hold it open.
const DRAIN: Duration = Duration::from_millis(500);
/// How much of what it writes on its error stream is kept.
const KEPT_ERRORS: usize = 16 * 1024;

/// A command, where it runs and what it is given.
#[derive(Clone, Copy)]
pub struct PipedJob<'a> {
    /// The line for the user's shell, or the program when there are arguments.
    pub command: &'a str,
    /// The arguments of a program that is started without a shell.
    pub args: Option<&'a [String]>,
    /// The folder it runs in.
    pub cwd: &'a Path,
    /// The variables it starts with.
    pub env: &'a Environment,
    /// More variables.
    pub also: &'a [(&'a str, String)],
}

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    /// Its exit code. `None` when a signal ended it.
    pub code: Option<i32>,
    /// What it wrote on its error stream, or the start of it.
    pub errors: String,
}

/// A command at work. Dropping it ends the command with everything it started.
pub struct Piped {
    stop: CancellationToken,
    output: ChildStdout,
    errors: oneshot::Receiver<Vec<u8>>,
    status: oneshot::Receiver<Option<i32>>,
    /// The exit code, and until when the rest of the output is waited for.
    over: Option<(Option<i32>, Instant)>,
}

impl Piped {
    /// Starts the command and gives it its input.
    pub fn start(job: PipedJob<'_>, input: Vec<u8>) -> Result<Self, String> {
        let mut command = to_run(job);
        command
            .current_dir(job.cwd)
            .env_clear()
            .envs(job.env.for_command())
            .envs(job.also.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| format!("cannot start: {error}"))?;
        let output = child.stdout.take().ok_or("cannot start: it has no output")?;
        if let Some(mut pipe) = child.stdin.take() {
            // One that does not read its input is none the worse for it.
            tokio::spawn(async move {
                let _ = pipe.write_all(&input).await;
            });
        }
        let (read, errors) = oneshot::channel();
        let pipe = child.stderr.take();
        tokio::spawn(async move {
            let _ = read.send(first_bytes(pipe).await);
        });
        let stop = CancellationToken::new();
        let (done, status) = oneshot::channel();
        let stopped = stop.clone();
        let watching = watch(child, stopped)?;
        tokio::spawn(async move {
            let _ = done.send(watching.await);
        });
        Ok(Self {
            stop,
            output,
            errors,
            status,
            over: None,
        })
    }

    /// The next piece of its output. `None` once there is no more.
    pub async fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut piece = vec![0; 8192];
        loop {
            let ends = self.over.map(|(_, ends)| ends);
            tokio::select! {
                biased;
                read = self.output.read(&mut piece) => {
                    piece.truncate(read?);
                    return Ok((!piece.is_empty()).then_some(piece));
                }
                code = &mut self.status, if ends.is_none() => {
                    self.over = Some((code.unwrap_or_default(), Instant::now() + DRAIN));
                }
                () = tokio::time::sleep_until(ends.unwrap_or_else(Instant::now)), if ends.is_some() => return Ok(None),
            }
        }
    }

    /// Waits for its end.
    pub async fn ended(mut self) -> Ended {
        let code = match self.over {
            Some((code, _)) => code,
            None => (&mut self.status).await.unwrap_or_default(),
        };
        let errors = tokio::time::timeout(DRAIN, &mut self.errors).await;
        let errors = errors.ok().and_then(Result::ok).unwrap_or_default();
        Ended {
            code,
            errors: String::from_utf8_lossy(&errors).into_owned(),
        }
    }
}

impl Drop for Piped {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// Reads all there is and keeps the start.
async fn first_bytes(pipe: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let mut kept = Vec::new();
    let Some(mut pipe) = pipe else {
        return kept;
    };
    let mut piece = [0; 8192];
    while let Ok(read) = pipe.read(&mut piece).await {
        if read == 0 {
            break;
        }
        let room = KEPT_ERRORS - kept.len();
        kept.extend_from_slice(&piece[..read.min(room)]);
    }
    kept
}

#[cfg(unix)]
fn to_run(job: PipedJob<'_>) -> Command {
    let mut command = match job.args {
        Some(args) => {
            let mut command = Command::new(job.command);
            command.args(args);
            command
        }
        None => {
            let mut command = Command::new(crate::command_session::shell_path(job.env));
            command.args(["-c", job.command]);
            command
        }
    };
    command.process_group(0);
    command
}

#[cfg(windows)]
fn to_run(job: PipedJob<'_>) -> Command {
    let mut command = match job.args {
        Some(args) => {
            let mut command = Command::new(job.command);
            command.args(args);
            command
        }
        None => {
            let mut command = Command::new("powershell.exe");
            command
                .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
                .arg(crate::command_session::script(job.command));
            command
        }
    };
    command.creation_flags(crate::command_session::CREATE_NO_WINDOW);
    command
}

/// Waits for the command. What it leaves running at its own end, such as a sound, runs on. Told to stop, it ends
/// with everything it started.
#[cfg(unix)]
fn watch(
    mut child: Child,
    stop: CancellationToken,
) -> Result<impl Future<Output = Option<i32>> + Send + 'static, String> {
    use crate::process_group::{Group, exited};
    use rustix::process::{Pid, Signal};
    let leader = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or("cannot start: it has no process id")?;
    let group = Group::new(leader);
    Ok(async move {
        tokio::select! {
            biased;
            _ = exited(leader) => {}
            () = stop.cancelled() => group.signal(Signal::KILL),
        }
        // It is reaped only now: until then no other group can have its id.
        group.release();
        child.wait().await.ok().and_then(|status| status.code())
    })
}

#[cfg(windows)]
fn watch(
    mut child: Child,
    stop: CancellationToken,
) -> Result<impl Future<Output = Option<i32>> + Send + 'static, String> {
    Ok(async move {
        let status = tokio::select! {
            biased;
            status = child.wait() => status,
            () = stop.cancelled() => {
                crate::win_tree::kill_tree(child.id()).await;
                child.wait().await
            }
        };
        status.ok().and_then(|status| status.code())
    })
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use ez_protocol::Environment;

    use super::{Ended, Piped, PipedJob};

    async fn run(command: &str, input: &str) -> Result<(String, Ended), Box<dyn std::error::Error>> {
        let env = Environment::current();
        let job = PipedJob {
            command,
            args: None,
            cwd: &std::env::temp_dir(),
            env: &env,
            also: &[("EZ_TEST", "there".to_owned())],
        };
        let mut piped = Piped::start(job, input.as_bytes().to_vec())?;
        let mut said = Vec::new();
        while let Some(piece) = piped.next().await? {
            said.extend(piece);
        }
        Ok((String::from_utf8(said)?, piped.ended().await))
    }

    #[tokio::test]
    async fn a_command_reads_its_input_and_answers() -> Result<(), Box<dyn std::error::Error>> {
        let (said, ended) = run("cat; echo $EZ_TEST; echo no >&2; exit 2", "hello ").await?;
        assert_eq!(said, "hello there\n");
        assert_eq!((ended.code, ended.errors.as_str()), (Some(2), "no\n"));
        Ok(())
    }

    #[tokio::test]
    async fn what_a_command_leaves_running_does_not_hold_it_up() -> Result<(), Box<dyn std::error::Error>> {
        let running = run("sleep 5 & echo done", "");
        let (said, ended) = tokio::time::timeout(Duration::from_secs(4), running).await??;
        assert_eq!((said.as_str(), ended.code), ("done\n", Some(0)));
        Ok(())
    }

    #[tokio::test]
    async fn dropping_it_ends_everything_it_started() -> Result<(), Box<dyn std::error::Error>> {
        let env = Environment::current();
        let job = PipedJob {
            command: "sleep 30 & echo $!; wait",
            args: None,
            cwd: &std::env::temp_dir(),
            env: &env,
            also: &[],
        };
        let mut piped = Piped::start(job, Vec::new())?;
        let said = piped.next().await?.unwrap_or_default();
        let child: i32 = String::from_utf8(said)?.trim().parse()?;
        drop(piped);
        let child = rustix::process::Pid::from_raw(child).ok_or("no process id")?;
        let gone = async {
            while rustix::process::test_kill_process(child).is_ok() {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), gone).await?;
        Ok(())
    }
}
