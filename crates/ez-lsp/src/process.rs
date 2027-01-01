//! Spawning a language server child process and ending its process group on drop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use ez_protocol::{Environment, Guests};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::known::{self, ServerSpec};
use crate::last_words::LastWords;
use crate::requests::{ServerConfig, ServerError};
use crate::server::Server;
use crate::{Launch, Wrap};

/// Outcome of attempting to locate and connect a language server.
pub(crate) enum ConnectOutcome {
    Ready(Arc<Server>),
    Missing,
    Failed(ServerError),
}

pub(crate) type ConnectFuture = Pin<Box<dyn Future<Output = ConnectOutcome> + Send>>;
pub(crate) type Connector = Box<dyn Fn(ServerSpec, Arc<SharedEnv>) -> ConnectFuture + Send + Sync>;

/// Session-wide settings shared by all language servers.
pub(crate) struct SharedEnv {
    pub(crate) guests: Guests,
    pub(crate) folder: PathBuf,
    pub(crate) env: Environment,
    pub(crate) wrap: Wrap,
    pub(crate) tell: Box<dyn Fn(String) + Send + Sync>,
}

/// Holds a spawned child process and kills its process group on drop on Unix.
pub(crate) struct ProcessGuard {
    child: Child,
    words: Option<LastWords>,
    #[cfg(unix)]
    group: Option<rustix::process::Pid>,
}

impl ProcessGuard {
    fn new(mut child: Child) -> Self {
        let words = child.stderr.take().map(LastWords::listen);
        #[cfg(unix)]
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(rustix::process::Pid::from_raw);
        Self {
            child,
            words,
            #[cfg(unix)]
            group,
        }
    }

    /// What the server prints beside its messages.
    pub(crate) fn last_words(&self) -> Option<LastWords> {
        self.words.clone()
    }
}

#[cfg(unix)]
impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.group.take() {
            // Killing before `child` is reaped prevents the PID from being reused by another group.
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        }
        let _ = self.child.start_kill();
    }
}

/// Looks up the server executable in `PATH`, wraps it, spawns it, and runs the handshake.
pub(crate) fn spawn_real_server(spec: ServerSpec, env: Arc<SharedEnv>) -> ConnectFuture {
    Box::pin(async move {
        let command = spec.command.clone();
        let search_env = env.env.clone();
        let program = tokio::task::spawn_blocking(move || known::find_program(&command, &search_env))
            .await
            .ok()
            .flatten();
        let Some(program) = program else {
            return ConnectOutcome::Missing;
        };
        let launch = (env.wrap)(Launch {
            program: program.to_string_lossy().into_owned(),
            args: spec.args.clone(),
            env: Vec::new(),
        });
        let config = ServerConfig {
            folder: env.folder.clone(),
            options: spec.options.clone(),
            start_limit: env.guests.start.map(Duration::from_secs),
        };
        match Server::spawn(launch, config, &env.env, &spec.env).await {
            Ok(server) => ConnectOutcome::Ready(Arc::new(server)),
            Err(error) => ConnectOutcome::Failed(error),
        }
    })
}

/// Starts a language server child with piped input and output and a sanitized environment.
pub(crate) fn spawn_process(
    launch: Launch,
    folder: &Path,
    env: &Environment,
    entry_env: &BTreeMap<String, String>,
) -> Result<(ChildStdout, ChildStdin, ProcessGuard), ServerError> {
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(folder)
        .env_clear()
        .envs(env.for_command())
        .envs(entry_env)
        .envs(launch.env)
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);

    let child = command.spawn().map_err(|error| ServerError::Start(error.to_string()))?;
    let mut guard = ProcessGuard::new(child);
    let stdin = guard
        .child
        .stdin
        .take()
        .ok_or_else(|| ServerError::Start("stdin pipe missing".to_owned()))?;
    let stdout = guard
        .child
        .stdout
        .take()
        .ok_or_else(|| ServerError::Start("stdout pipe missing".to_owned()))?;
    Ok((stdout, stdin, guard))
}
