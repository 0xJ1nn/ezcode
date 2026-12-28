//! Print and JSON mode: one turn without a screen.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ez_core::{AllowTrustedGate, DenyAllGate, EventBus, LogError, Session, SessionStore, TurnEnd, visible_text};
use ez_models::{Catalog, Provider, default_catalog_cache_path, local_address};
use ez_protocol::{Config, Effort, Environment, Event, ModelId, Thinking, ToolResult};
use tokio_util::sync::CancellationToken;

use crate::output;
use ez_server::find_key_with;
use ez_server::models_here;
use ez_server::{BuiltinTools, McpServers, SessionHooks};
use ez_server::{Configured, Connected, connect};
use ez_server::{Instructions, language_servers, run_prompt, session_setup, session_setup_with, skills_for};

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
    /// Whether to leave AGENTS.md instructions out of the system prompt.
    pub(crate) no_agents_md: bool,
    /// The saved session to continue, if any.
    pub(crate) resume: Option<&'a Resume>,
    /// A model chosen on the command line, which wins over the resumed session's model.
    pub(crate) model_override: Option<ModelId>,
    /// The effort chosen on the command line, when it was.
    pub(crate) effort: Option<Effort>,
}

const CATALOG_WAIT: Duration = Duration::from_secs(5);

/// A script needs the limits of one model, which seldom change, so it does not wait for upstream every time.
const CATALOG_KEEP: Duration = Duration::from_secs(24 * 60 * 60);

mod signals;

use signals::start_watcher;
pub(crate) use signals::{Interrupted, interrupted_code};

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
    let store = session_store(request.no_session)?;
    let id = request
        .resume
        .map_or_else(ez_core::clock::new_session_id, |resume| resume.id.clone());
    let setup = if request.no_agents_md {
        session_setup_with(id, request.cwd, request.cfg, bus, store, Instructions::Exclude)
    } else {
        session_setup(id, request.cwd, request.cfg, bus, store)
    };
    let mut session = match request.resume {
        Some(resume) => Session::resume(setup, &resume.events),
        None => Session::start(setup),
    };
    let model = request.model_override.clone().unwrap_or_else(|| session.model.clone());
    let env = Environment::current();
    let configured = Configured::new(request.cfg);
    let provider = match connect_model(request.cfg, &model, &configured, &env, &cancel).await {
        Some(Ok(provider)) => provider,
        Some(Err(error)) => return Err(error),
        None => return Err(stopped(&signal)),
    };
    if let Some(model) = request.model_override.clone() {
        if request.resume.is_some() && model != session.model {
            session.switch_model(model);
        } else {
            session.model = model;
        }
    }
    if let Some(wanted) = request.effort
        && request.output == Output::Text
    {
        let name = if model.id.is_empty() {
            "this model"
        } else {
            model.id.as_str()
        };
        match provider.limits().thinks.ask(wanted) {
            Thinking::Unsaid => output::error_line(&format!("effort not changed: {name} has no effort levels")),
            Thinking::On { level: Some(level), .. } if level != wanted => {
                output::error_line(&format!("{name} thinks at {}", level.name()));
            }
            Thinking::On { .. } | Thinking::Off => {}
        }
    }
    let mcp = McpServers::new(request.cfg, request.cwd, env.clone());
    let lines = tokio::select! {
        lines = mcp.get_ready() => lines,
        () = cancel.cancelled() => Vec::new(),
    };
    lines.into_iter().for_each(tell);
    let hooks = SessionHooks::new(request.cfg, request.cwd, env.clone());
    session.set_hooks(hooks.ready(tell).await);
    session.set_code_checks(language_servers(request.cfg, &session, env.clone(), tell));
    let tools = BuiltinTools::new(skills_for(request.cwd), env)
        .with_search(request.cfg.web_search.clone())
        .with_outside(mcp.tools());
    let end = if request.allow_trusted {
        run_prompt(
            &mut session,
            request.prompt,
            &provider,
            &tools,
            &AllowTrustedGate,
            cancel,
        )
        .await
    } else {
        run_prompt(&mut session, request.prompt, &provider, &tools, &DenyAllGate, cancel).await
    };
    ez_server::record_turn_usage(&mut session);
    let finish = Finish {
        request,
        signal: &signal,
        watcher,
        printer,
        broken: &broken,
        fatal: &fatal,
    };
    finish_headless(session, end, finish).await
}

/// Says a line of a guest, such as a hook or a server, beside the reply.
fn tell(line: String) {
    output::error_line(&format!("ez: {}", visible_text(&line)));
}

fn session_store(no_session: bool) -> Result<Option<SessionStore>> {
    if no_session {
        return Ok(None);
    }
    match ez_core::session_log::default_sessions_dir() {
        Some(dir) => {
            Ok(Some(SessionStore::open(dir).map_err(|error| {
                anyhow!("cannot open the saved sessions folder: {error}")
            })?))
        }
        None => Ok(None),
    }
}

/// Finds the provider's catalog entry and key, then connects it. `None` when the user stopped it.
async fn connect_model(
    cfg: &Config,
    model: &ModelId,
    configured: &Configured,
    env: &Environment,
    cancel: &CancellationToken,
) -> Option<Result<Connected>> {
    // The key can wait for the user to open the keychain.
    let found = async {
        let catalog = catalog_for(cfg, model).await;
        let listed = catalog
            .list
            .provider(&model.provider)
            .and_then(|entry| entry.key_env.as_deref());
        let key = find_key_with(&model.provider, configured, listed, env).await;
        (catalog, key)
    };
    tokio::select! {
        found = found => {
            let (catalog, key) = found;
            Some(connect(model, configured, &catalog, env, key).map_err(anyhow::Error::from))
        }
        () = cancel.cancelled() => None,
    }
}

struct Finish<'a> {
    request: Request<'a>,
    signal: &'a Mutex<Option<Interrupted>>,
    watcher: tokio::task::JoinHandle<()>,
    printer: tokio::task::JoinHandle<()>,
    broken: &'a AtomicBool,
    fatal: &'a Mutex<Option<String>>,
}

async fn finish_headless(mut session: Session, end: TurnEnd, finish: Finish<'_>) -> Result<()> {
    let Finish {
        request,
        signal,
        watcher,
        printer,
        broken,
        fatal,
    } = finish;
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
        TurnEnd::Stopped => Err(stopped(signal)),
        TurnEnd::Failed(message) => bail!("{message}"),
    }
}

async fn catalog_for(cfg: &Config, model: &ModelId) -> Catalog {
    let cache = default_catalog_cache_path();
    let mut catalog = Catalog::load(cache.as_deref(), None);
    let _ = tokio::time::timeout(CATALOG_WAIT, catalog.refresh(cache.as_deref(), CATALOG_KEEP)).await;
    if local_address(&model.provider).is_some() {
        catalog.set_local(models_here(cfg, &catalog).await, cache.as_deref());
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
