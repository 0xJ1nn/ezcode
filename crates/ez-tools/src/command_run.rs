//! Runs one command in a terminal of its own, keeps what it prints, and ends it with everything it started.

use crate::environment::Environment;
use crate::shell_output;
use crate::sites::Sites;
use crate::terminal_text::TerminalText;
use ez_sandbox::Fence;
use portable_pty::{CommandBuilder, PtyPair, PtySize, native_pty_system};
use rustix::io::retry_on_intr;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, WaitOptions, kill_process_group, waitid, waitpid};
use std::ffi::OsStr;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// The rows of the terminal a command sees.
const TERMINAL_ROWS: u16 = 50;
/// The columns of the terminal a command sees.
const TERMINAL_COLUMNS: u16 = 200;
/// How many times opening a terminal is tried.
const OPEN_ATTEMPTS: u32 = 10;
/// The pause between two of those tries.
const OPEN_PAUSE: Duration = Duration::from_millis(10);
/// How long the rest of the output is read once the command has ended.
const DRAIN: Duration = Duration::from_millis(500);
/// How long the group has to end after SIGTERM before SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(2);
/// How often a command that is over its time is looked at while it waits for an answer.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// What a call returns when the user stopped the turn.
const CANCELLED: &str = "the call was cancelled";
/// The shells a command may run in when `SHELL` names one we know.
const SHELLS: [&str; 3] = ["bash", "zsh", "sh"];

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
    let Session {
        group,
        output,
        mut reader,
        mut status,
    } = Session::start(open_terminal().await?, job)?;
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
            exit = &mut status => break Ending::Exited(exit.unwrap_or(Exit::Unknown)),
        }
    };
    if let Ending::Exited(exit) = ending {
        read_rest(&mut reader).await;
        let text = shell_output::trim_for_model(take(&output)).await;
        return Ok(match exit.note() {
            Some(note) => with_note(&text, &note),
            None => text,
        });
    }
    terminate(&group, &mut status).await;
    read_rest(&mut reader).await;
    if matches!(ending, Ending::Cancelled) {
        return Err(CANCELLED.to_owned());
    }
    let note = format!(
        "[timed out after {}s; pass a larger timeout_seconds to allow more time]",
        timeout.as_secs()
    );
    Err(with_note(&shell_output::trim_for_model(take(&output)).await, &note))
}

/// Waits for the output to end, for at most 500 ms, in case a process still holds the terminal.
async fn read_rest(reader: &mut oneshot::Receiver<()>) {
    let _ = tokio::time::timeout(DRAIN, &mut *reader).await;
}

/// The text the command printed so far.
fn take(output: &Mutex<TerminalText>) -> String {
    output.lock().unwrap_or_else(PoisonError::into_inner).text()
}

/// The command's output with `note` as its last line.
fn with_note(text: &str, note: &str) -> String {
    if text.is_empty() {
        return note.to_owned();
    }
    if text.ends_with('\n') {
        return format!("{text}{note}");
    }
    format!("{text}\n{note}")
}

/// Asks the group to end, and kills it if it is still there after two seconds.
async fn terminate(group: &Group, status: &mut oneshot::Receiver<Exit>) {
    group.signal(Signal::TERM);
    if tokio::time::timeout(KILL_GRACE, &mut *status).await.is_ok() {
        return;
    }
    group.signal(Signal::KILL);
    let _ = tokio::time::timeout(KILL_GRACE, &mut *status).await;
}

/// How the command ended.
#[derive(Clone, Copy, Debug)]
enum Exit {
    /// It exited by itself with this code.
    Code(i32),
    /// A signal ended it.
    Signal(i32),
    /// The wait reported nothing we understand.
    Unknown,
}

impl Exit {
    /// The line a failed command ends its output with, or nothing when it succeeded.
    fn note(self) -> Option<String> {
        match self {
            Exit::Code(0) => None,
            Exit::Code(code) => Some(format!("[exit code {code}]")),
            Exit::Signal(number) => Some(format!("[{}]", signal_name(number))),
            Exit::Unknown => Some("[exit status unknown]".to_owned()),
        }
    }
}

/// The name of a signal, such as `SIGTERM`, or its number when it has no name.
fn signal_name(number: i32) -> String {
    let Some(named) = Signal::from_named_raw(number) else {
        return format!("signal {number}");
    };
    // Rustix prints a signal as `"Signal::TERM"`, quotes included.
    let name = format!("{named:?}");
    format!("SIG{}", name.trim_matches('"').trim_start_matches("Signal::"))
}

/// The process group a command runs in, killed when the call ends before the command does.
struct Group {
    leader: Pid,
    ended: Arc<Mutex<bool>>,
}

impl Group {
    /// Sends a signal to the whole group, unless it has ended already.
    fn signal(&self, signal: Signal) {
        // Held across the kill, so the leader cannot be reaped and its id reused in between.
        let ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        if !*ended {
            let _ = kill_process_group(self.leader, signal);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.signal(Signal::KILL);
    }
}

/// One run of a command: what it is in, what it printed, and how it ended.
struct Session {
    group: Group,
    output: Arc<Mutex<TerminalText>>,
    reader: oneshot::Receiver<()>,
    status: oneshot::Receiver<Exit>,
}

impl Session {
    /// Starts the command in the terminal, and starts reading what it prints.
    fn start(pair: PtyPair, job: Job<'_>) -> Result<Self, String> {
        // Taken before the command starts, so a failure here leaves nothing running.
        let terminal = pair
            .master
            .try_clone_reader()
            .map_err(|error| format!("cannot read the terminal: {error}"))?;
        let shell = shell_path(job.env);
        // A terminal is the command's input, which a command that reads would wait on.
        // Execing the shell with /dev/null as its input ends such a command instead.
        let args = ["-c", r#"exec "$0" -c "$1" </dev/null"#, &shell, job.command].map(str::to_owned);
        let mut builder = match job.fence {
            None => {
                let mut builder = clean_builder("/bin/sh", job.env);
                builder.args(&args);
                builder
            }
            Some(fence) => {
                let fenced = fence
                    .wrap("/bin/sh", &args)
                    .ok_or("there is no sandbox on this system")?;
                let mut builder = clean_builder(&fenced.program, job.env);
                builder.args(&fenced.args);
                for (name, value) in &fenced.env {
                    builder.env(name, value);
                }
                builder
            }
        };
        builder.cwd(job.cwd);
        builder.env("TERM", "dumb");
        builder.env("PAGER", "cat");
        builder.env("GIT_PAGER", "cat");
        let child = pair
            .slave
            .spawn_command(builder)
            .map_err(|error| format!("cannot start {shell}: {error}"))?;
        let leader = child
            .process_id()
            .and_then(|pid| i32::try_from(pid).ok())
            .and_then(Pid::from_raw)
            .ok_or_else(|| format!("cannot start {shell}: it has no process id"))?;
        drop(pair);
        let (output, reader) = read_output(terminal);
        let (ended, status) = wait_for_exit(leader);
        Ok(Self {
            group: Group { leader, ended },
            output,
            reader,
            status,
        })
    }
}

/// Opens the terminal a command runs in.
async fn open_terminal() -> Result<PtyPair, String> {
    let size = PtySize {
        rows: TERMINAL_ROWS,
        cols: TERMINAL_COLUMNS,
        pixel_width: 0,
        pixel_height: 0,
    };
    let mut attempt = 1;
    loop {
        match native_pty_system().openpty(size) {
            Ok(pair) => return Ok(pair),
            // When many open at once, macOS can fail with its internal "open again" code, -6.
            Err(_) if attempt < OPEN_ATTEMPTS => attempt += 1,
            Err(error) => return Err(format!("cannot open a terminal: {error}")),
        }
        tokio::time::sleep(OPEN_PAUSE).await;
    }
}

/// Reads what the terminal prints into a buffer that stays bounded, on its own thread.
fn read_output(mut terminal: Box<dyn Read + Send>) -> (Arc<Mutex<TerminalText>>, oneshot::Receiver<()>) {
    let output = Arc::new(Mutex::new(TerminalText::new()));
    let (done, finished) = oneshot::channel();
    // A terminal that never closes would hold a blocking task forever, and the runtime
    // would wait for it when shutting down; a thread is never waited on.
    std::thread::spawn({
        let output = Arc::clone(&output);
        move || {
            let mut buffer = [0u8; 8192];
            loop {
                match terminal.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => output
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(&buffer[..read]),
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = done.send(());
        }
    });
    (output, finished)
}

/// Waits for the leader to exit, kills what is left of its group, then reaps it.
fn wait_for_exit(leader: Pid) -> (Arc<Mutex<bool>>, oneshot::Receiver<Exit>) {
    let ended = Arc::new(Mutex::new(false));
    let (done, finished) = oneshot::channel();
    std::thread::spawn({
        let ended = Arc::clone(&ended);
        move || {
            // Waiting without reaping keeps the leader's id taken, so the group kill
            // cannot reach a process that was given that id once it is free.
            let _ = retry_on_intr(|| waitid(WaitId::Pid(leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT));
            let mut ended = ended.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = kill_process_group(leader, Signal::KILL);
            let status = retry_on_intr(|| waitpid(Some(leader), WaitOptions::empty()));
            *ended = true;
            drop(ended);
            let exit = match status {
                Ok(Some((_, status))) if status.exited() => Exit::Code(status.exit_status().unwrap_or(-1)),
                Ok(Some((_, status))) if status.signaled() => Exit::Signal(status.terminating_signal().unwrap_or(0)),
                _ => Exit::Unknown,
            };
            let _ = done.send(exit);
        }
    });
    (ended, finished)
}

/// A program that starts with these variables and no others.
fn clean_builder(program: impl AsRef<OsStr>, env: &Environment) -> CommandBuilder {
    let mut builder = CommandBuilder::new(program);
    builder.env_clear();
    for (name, value) in env.iter() {
        builder.env(name, value);
    }
    builder
}

/// The shell a command runs in: `SHELL` when it is one we know, `/bin/sh` otherwise.
fn shell_path(env: &Environment) -> String {
    let shell = env.get("SHELL").unwrap_or_default();
    let name = Path::new(shell)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if SHELLS.contains(&name) {
        return shell.to_owned();
    }
    "/bin/sh".to_owned()
}
