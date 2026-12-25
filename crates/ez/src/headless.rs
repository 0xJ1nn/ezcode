//! Print and JSON mode: one turn without a screen.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ez_core::config::Config;
use ez_core::{AllowTrustedGate, DenyAllGate, EventBus, LogError, Session, SessionStore, TurnEnd, visible_text};
use ez_models::{Catalog, default_catalog_cache_path, installed_models, local_address};
use ez_protocol::{Event, ModelId, ToolResult};
use ez_tools::Environment;
use tokio_util::sync::CancellationToken;

use crate::output;
use crate::providers::{Configured, connect, find_key};
use crate::tools_adapter::BuiltinTools;
use crate::tui_session::{session_setup, skills_for};

/// What a headless turn writes to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// What the model said.
    Text,
    /// Every event, one JSON object per line.
    Events,
}

/// A saved session opened for resume, with the folder it worked in.
pub(crate) struct Resume {
    /// The session identifier.
    pub(crate) id: String,
    /// The session's recorded working directory.
    pub(crate) cwd: PathBuf,
    /// Every valid event read from its log.
    pub(crate) events: Vec<Event>,
}

/// Everything one headless run needs.
pub(crate) struct Request<'a> {
    /// The loaded configuration, overrides applied.
    pub(crate) cfg: &'a Config,
    /// The working directory, or the resumed session's folder.
    pub(crate) cwd: &'a Path,
    /// The prompt to send.
    pub(crate) prompt: &'a str,
    /// Where the reply goes.
    pub(crate) output: Output,
    /// Whether trusted actions are allowed without a screen.
    pub(crate) allow_trusted: bool,
    /// Whether to run without saving a session log.
    pub(crate) no_session: bool,
    /// The saved session to continue, if any.
    pub(crate) resume: Option<&'a Resume>,
    /// A model chosen on the command line, which wins over the resumed session's model.
    pub(crate) model_override: Option<ModelId>,
}

const CATALOG_WAIT: Duration = Duration::from_secs(5);

/// A signal that ended the run, with the exit code a shell expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interrupted {
    /// SIGINT or Ctrl-C.
    Interrupt,
    /// SIGTERM.
    Terminate,
    /// The number of a signal that closed the screen.
    Screen(i32),
}

impl Interrupted {
    /// The conventional process exit code for this signal.
    pub(crate) fn exit_code(self) -> u8 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
            Self::Screen(number) => u8::try_from(128 + number).unwrap_or(1),
        }
    }
}

impl std::fmt::Display for Interrupted {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("stopped")
    }
}

impl std::error::Error for Interrupted {}

/// The exit code to use when a headless run was stopped by a signal.
pub(crate) fn interrupted_code(error: &anyhow::Error) -> Option<u8> {
    error.downcast_ref::<Interrupted>().map(|signal| signal.exit_code())
}

/// Loads a saved session's events and working folder for headless resume.
pub(crate) fn load_session(id: &str) -> Result<Resume> {
    let dir = ez_core::session_log::default_sessions_dir()
        .context("cannot resume a session without a home or state folder")?;
    let store = SessionStore::open(dir).context("cannot open the saved sessions folder")?;
    let events = store.load(id).map_err(|error| match error {
        LogError::Missing(_) => anyhow!("cannot resume session `{id}`: there is no session `{id}`"),
        LogError::InvalidId(_) => anyhow!("cannot resume session `{id}`: invalid session id"),
        other => anyhow!("cannot resume session `{id}`: {other}"),
    })?;
    let cwd = events
        .iter()
        .find_map(|event| match event {
            Event::SessionStarted { cwd, .. } => Some(PathBuf::from(cwd)),
            _ => None,
        })
        .ok_or_else(|| anyhow!("cannot resume session `{id}`: its log has no start record"))?;
    if !cwd.is_dir() {
        bail!("cannot resume session `{id}`: its folder {} is gone", cwd.display());
    }
    Ok(Resume {
        id: id.to_owned(),
        cwd,
        events,
    })
}

/// Runs one turn and prints it.
pub(crate) async fn run_headless(request: Request<'_>) -> Result<()> {
    let cancel = CancellationToken::new();
    let (watcher, signal) = start_watcher(&cancel);
    let bus = EventBus::default();
    let broken = Arc::new(AtomicBool::new(false));
    let fatal = Arc::new(Mutex::new(None));
    let printer = spawn_printer(
        &bus,
        request.output,
        cancel.clone(),
        Arc::clone(&broken),
        Arc::clone(&fatal),
    );
    let store = if request.no_session {
        None
    } else {
        match ez_core::session_log::default_sessions_dir() {
            Some(dir) => Some(
                SessionStore::open(dir).map_err(|error| anyhow!("cannot open the saved sessions folder: {error}"))?,
            ),
            None => None,
        }
    };
    let id = request
        .resume
        .map_or_else(ez_core::clock::new_session_id, |resume| resume.id.clone());
    let setup = session_setup(id, request.cwd, request.cfg, bus, store);
    let mut session = match request.resume {
        Some(resume) => Session::resume(setup, &resume.events),
        None => Session::start(setup),
    };
    let model = request.model_override.clone().unwrap_or_else(|| session.model.clone());
    let env = Environment::current();
    // The key can wait for the user to open the keychain.
    let found = async {
        (
            catalog_for(request.cfg, &model).await,
            find_key(&model.provider, &env).await,
        )
    };
    let (catalog, key) = tokio::select! {
        found = found => found,
        () = cancel.cancelled() => return Err(stopped(&signal)),
    };
    let provider = connect(&model, &Configured::new(request.cfg), &catalog, &env, key)?;
    // Only now, so a session keeps its model when the new one cannot be used.
    if request.resume.is_some() && model != session.model {
        session.switch_model(model);
    } else {
        session.model = model;
    }
    let tools = BuiltinTools::new(skills_for(request.cwd), env);
    let end = if request.allow_trusted {
        session
            .run_turn(request.prompt, &provider, &tools, &AllowTrustedGate, cancel)
            .await
    } else {
        session
            .run_turn(request.prompt, &provider, &tools, &DenyAllGate, cancel)
            .await
    };
    watcher.abort();
    let _ = watcher.await;
    if let Some(error) = session.take_save_error() {
        output::error_line(&format!("ez: this session is no longer saved: {error}"));
    }
    drop(session);
    let _ = printer.await;
    if let Some(error) = fatal.lock().unwrap_or_else(PoisonError::into_inner).take() {
        bail!("{error}");
    }
    if broken.load(Ordering::SeqCst) {
        return Ok(());
    }
    match end {
        TurnEnd::Done(text) => {
            if request.output == Output::Text {
                let said = if std::io::stdout().is_terminal() {
                    visible_text(&text)
                } else {
                    text
                };
                output::line(&said)?;
            }
            Ok(())
        }
        TurnEnd::Stopped => Err(stopped(&signal)),
        TurnEnd::Failed(message) => bail!("{message}"),
    }
}

async fn catalog_for(cfg: &Config, model: &ModelId) -> Catalog {
    let cache = default_catalog_cache_path();
    let mut catalog = Catalog::load(cache.as_deref(), None);
    let _ = tokio::time::timeout(CATALOG_WAIT, catalog.refresh(cache.as_deref())).await;
    if local_address(&model.provider).is_some() {
        let own = cfg
            .base_url
            .as_deref()
            .filter(|_| cfg.provider == model.provider)
            .map(|address| (model.provider.as_str(), address));
        catalog.set_local(installed_models(own).await, cache.as_deref());
    }
    catalog
}

fn stopped(seen: &Mutex<Option<Interrupted>>) -> anyhow::Error {
    let signal = *seen.lock().unwrap_or_else(PoisonError::into_inner);
    signal.map_or_else(|| anyhow!("stopped"), anyhow::Error::from)
}

fn spawn_printer(
    bus: &EventBus,
    output: Output,
    cancel: CancellationToken,
    broken: Arc<AtomicBool>,
    fatal: Arc<Mutex<Option<String>>>,
) -> tokio::task::JoinHandle<()> {
    let mut events = bus.subscribe();
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            match output {
                Output::Events => {
                    let line = match serde_json::to_string(&event) {
                        Ok(line) => line,
                        Err(error) => {
                            *fatal.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(format!("cannot encode a JSON event: {error}"));
                            cancel.cancel();
                            break;
                        }
                    };
                    if let Err(error) = output::line(&line) {
                        if error.kind() == std::io::ErrorKind::BrokenPipe {
                            broken.store(true, Ordering::SeqCst);
                        } else {
                            *fatal.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(format!("cannot write a JSON event: {error}"));
                        }
                        cancel.cancel();
                        break;
                    }
                }
                Output::Text => {
                    if let Some(line) = tool_error(&event) {
                        output::error_line(&line);
                    }
                }
            }
        }
    })
}

fn tool_error(event: &Event) -> Option<String> {
    if let Event::ToolResultEvent {
        result: ToolResult::Error { message },
        ..
    } = event
    {
        Some(format!("ez: {}", visible_text(message)))
    } else {
        None
    }
}

type SignalWatcher = (tokio::task::JoinHandle<()>, Arc<Mutex<Option<Interrupted>>>);

fn start_watcher(cancel: &CancellationToken) -> SignalWatcher {
    let seen = Arc::new(Mutex::new(None));
    // Taken here and not in the task, so no ctrl+c comes before it.
    #[cfg(unix)]
    let task = {
        use tokio::signal::unix::{SignalKind, signal};
        let taken = (signal(SignalKind::interrupt()), signal(SignalKind::terminate()));
        tokio::spawn(watch_signals(taken, cancel.clone(), Arc::clone(&seen)))
    };
    #[cfg(not(unix))]
    let task = tokio::spawn(watch_signals(cancel.clone(), Arc::clone(&seen)));
    (task, seen)
}

#[cfg(unix)]
type Taken = std::io::Result<tokio::signal::unix::Signal>;

#[cfg(unix)]
async fn watch_signals(taken: (Taken, Taken), cancel: CancellationToken, seen: Arc<Mutex<Option<Interrupted>>>) {
    let (Ok(mut interrupt), Ok(mut terminate)) = taken else {
        return;
    };
    loop {
        let signal = tokio::select! {
            _ = interrupt.recv() => Interrupted::Interrupt,
            _ = terminate.recv() => Interrupted::Terminate,
        };
        record_signal(&seen, &cancel, signal);
    }
}

#[cfg(not(unix))]
async fn watch_signals(cancel: CancellationToken, seen: Arc<Mutex<Option<Interrupted>>>) {
    while tokio::signal::ctrl_c().await.is_ok() {
        record_signal(&seen, &cancel, Interrupted::Interrupt);
    }
}

fn record_signal(seen: &Mutex<Option<Interrupted>>, cancel: &CancellationToken, signal: Interrupted) {
    let mut held = seen.lock().unwrap_or_else(PoisonError::into_inner);
    if held.is_some() {
        // A second signal means the user does not want to wait for the turn to wind down.
        std::process::exit(i32::from(signal.exit_code()));
    }
    *held = Some(signal);
    drop(held);
    cancel.cancel();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_errors_are_escaped_for_stderr() {
        let event = Event::ToolResultEvent {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            result: ToolResult::Error {
                message: "denied\u{1b}[2J".to_owned(),
            },
        };
        assert_eq!(tool_error(&event).as_deref(), Some("ez: denied\\u{1b}[2J"));
        let event = Event::ToolResultEvent {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            result: ToolResult::Ok {
                output: serde_json::json!({"ok": true}),
            },
        };
        assert_eq!(tool_error(&event), None);
    }

    #[test]
    fn signal_codes_match_the_shell() {
        let error: anyhow::Error = Interrupted::Interrupt.into();
        assert_eq!(interrupted_code(&error), Some(130));
        assert_eq!(Interrupted::Terminate.exit_code(), 143);
        assert_eq!(interrupted_code(&anyhow!("other")), None);
    }
}
