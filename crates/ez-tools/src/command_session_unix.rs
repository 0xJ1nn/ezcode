//! Starts a command in a terminal of its own, in the user's shell. The Unix half of `command_run`.

use crate::command_run::{AI_AGENT, Job};
use crate::exit::Exit;
use crate::process_group::{Group, terminate};
use crate::terminal_text::TerminalText;
use ez_protocol::Environment;
use portable_pty::{CommandBuilder, PtyPair, PtySize, native_pty_system};
use rustix::process::Pid;
use std::ffi::OsStr;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;

/// The rows of the terminal a command sees.
const TERMINAL_ROWS: u16 = 50;
/// The columns of the terminal a command sees.
const TERMINAL_COLUMNS: u16 = 200;
/// How many times opening a terminal is tried.
const OPEN_ATTEMPTS: u32 = 10;
/// The pause between two of those tries.
const OPEN_PAUSE: Duration = Duration::from_millis(10);
/// The shells a command may run in when `SHELL` names one we know.
const SHELLS: [&str; 3] = ["bash", "zsh", "sh"];

/// One run of a command: what it is in, what it printed, and how it ended.
pub(crate) struct Session {
    group: Group,
    pub(crate) output: Arc<Mutex<TerminalText>>,
    pub(crate) reader: oneshot::Receiver<()>,
    pub(crate) status: oneshot::Receiver<Exit>,
}

impl Session {
    /// Starts the command in a terminal of its own, and starts reading what it prints.
    pub(crate) async fn start(job: Job<'_>) -> Result<Self, String> {
        Self::start_in(open_terminal().await?, job)
    }

    /// Ends the command with everything it started.
    pub(crate) async fn end(&mut self) {
        terminate(&self.group, &mut self.status).await;
    }

    fn start_in(pair: PtyPair, job: Job<'_>) -> Result<Self, String> {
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
        builder.env("AI_AGENT", AI_AGENT);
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
        let group = Group::new(leader);
        let status = group.watch();
        Ok(Self {
            group,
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

/// A program that starts with these variables and no others.
fn clean_builder(program: impl AsRef<OsStr>, env: &Environment) -> CommandBuilder {
    let mut builder = CommandBuilder::new(program);
    builder.env_clear();
    for (name, value) in env.for_command() {
        builder.env(name, value);
    }
    builder
}

/// The shell a command runs in: `SHELL` when it is one we know, `/bin/sh` otherwise.
pub(crate) fn shell_path(env: &Environment) -> String {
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
