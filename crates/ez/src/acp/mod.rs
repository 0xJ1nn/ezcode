//! `ez acp`: ez in an editor, through the Agent Client Protocol.
//!
//! Each session of the editor is a window of its own on the background server, as a tab of the terminal is. So it goes
//! on when the editor closes, and can be opened in the terminal.

mod editor;
mod hearing;
mod options;
mod rpc;
mod servers;
mod session;
mod words;

use std::collections::HashMap;
use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use ez_client::Link;
use ez_core::{SessionStore, load_config, user_config_path};
use ez_protocol::{Environment, ModelId, ModelList, SessionAction, Start, UiAction};
use serde_json::{Value, json};

use self::editor::Editor;
use self::options::{Choice, Providers};
use self::rpc::{Line, Refusal, text};
use self::servers::read_servers;
use self::session::Session;
use self::words::read_prompt;
use crate::headless::load_session;
use crate::{ignored_note, output};

/// The version of the protocol spoken here.
const VERSION: u64 = 1;

/// Serves an editor on standard input and output until it is gone.
pub(crate) fn run() -> anyhow::Result<()> {
    if std::io::stdin().is_terminal() {
        output::error_line(
            "ez acp speaks JSON-RPC over stdin/stdout for editors such as Zed or JetBrains — it is not an interactive terminal command.",
        );
        output::error_line(
            "Add `\"command\": \"ez\", \"args\": [\"acp\"]` to your editor's agent settings, or run `ez acp --help` for details.",
        );
        return Ok(());
    }
    let mut program = Acp {
        editor: Arc::new(Editor::new(std::io::stdout())),
        greeted: false,
        sessions: HashMap::new(),
    };
    for line in std::io::stdin().lock().lines() {
        let line = line.context("cannot read what the editor says")?;
        if !line.trim().is_empty() {
            program.take(&line);
        }
    }
    // Their turns go on in the background server.
    program.sessions.values().for_each(|open| open.link.close());
    Ok(())
}

struct Acp {
    editor: Arc<Editor>,
    greeted: bool,
    sessions: HashMap<String, Open>,
}

/// An open session, and its connection.
struct Open {
    session: Arc<Session>,
    link: Arc<Link>,
}

impl Open {
    fn pass(&self, id: &str, action: SessionAction) {
        self.link.pass(UiAction::Session(id.to_owned(), action));
    }
}

/// What follows a request.
enum Reply {
    Now(Value),
    /// The session answers it, now or when it knows more.
    BySession,
}

impl Acp {
    fn take(&mut self, line: &str) {
        match rpc::read(line) {
            Ok(Line::Request { id, method, params }) => match self.request(&id, &method, &params) {
                Ok(Reply::Now(result)) => self.editor.answer(&id, Ok(result)),
                Ok(Reply::BySession) => {}
                Err(refusal) => self.editor.answer(&id, Err(refusal)),
            },
            Ok(Line::Notice { method, params }) => {
                if method == "session/cancel"
                    && let Ok((id, open)) = self.session(&params)
                    && let Some(action) = open.session.cancel()
                {
                    open.pass(id, action);
                }
            }
            Ok(Line::Answer { id, result }) => self.answered(&id, result.as_ref()),
            Err((id, refusal)) => self.editor.answer(&id, Err(refusal)),
        }
    }

    fn request(&mut self, id: &Value, method: &str, params: &Value) -> Result<Reply, Refusal> {
        if method == "initialize" {
            self.greeted = true;
            return Ok(Reply::Now(greeting(params)));
        }
        if !self.greeted {
            return Err(Refusal::invalid_request("`initialize` comes first"));
        }
        match method {
            "session/new" => self.begin(id, params),
            "session/load" => self.open(id, params, true),
            "session/resume" => self.open(id, params, false),
            "session/list" => list(params).map(Reply::Now),
            "session/prompt" => {
                let (session, open) = self.session(params)?;
                let action = open.session.prompt(id.clone(), read_prompt(params)?)?;
                open.pass(session, action);
                Ok(Reply::BySession)
            }
            "session/set_mode" => {
                let (session, open) = self.session(params)?;
                open.pass(session, open.session.choose_mode(text(params, "modeId")?)?);
                Ok(Reply::Now(json!({})))
            }
            "session/set_config_option" => {
                let (session, open) = self.session(params)?;
                let action = open.session.choose(text(params, "configId")?, text(params, "value")?)?;
                open.pass(session, action);
                Ok(Reply::Now(open.session.options()))
            }
            "session/close" => {
                let (session, open) = self.session(params)?;
                open.session.end();
                // The server stops what it does.
                open.link.pass(UiAction::Close(session.to_owned()));
                open.link.close();
                self.sessions.remove(session);
                Ok(Reply::Now(json!({})))
            }
            _ => Err(Refusal::no_method(method)),
        }
    }

    fn session<'a>(&self, params: &'a Value) -> Result<(&'a str, &Open), Refusal> {
        let id = text(params, "sessionId")?;
        let open = self.sessions.get(id).filter(|open| open.session.is_open());
        let open = open.ok_or_else(|| Refusal::no_session(id, format!("the session `{id}` is not open here")))?;
        Ok((id, open))
    }

    /// Begins a session in the folder the editor names.
    fn begin(&mut self, request: &Value, params: &Value) -> Result<Reply, Refusal> {
        let (start, choice) = starting(folder(params)?, params)?;
        if choice.model.id.is_empty() {
            let why = "there is no model yet. Run `ez setup` in a terminal to choose one";
            return Err(Refusal::needs_setup(why));
        }
        let id = ez_core::clock::new_session_id();
        let session = Session::new(id.clone(), start.cwd.clone(), Arc::clone(&self.editor), choice);
        let session = Arc::new(session);
        // The editor has to know the session before it hears of it.
        session.known(request);
        let link = connect(&session, start);
        self.sessions.insert(id, Open { session, link });
        Ok(Reply::BySession)
    }

    /// Opens a saved session, in this program or any other window of ez.
    fn open(&mut self, request: &Value, params: &Value, shows: bool) -> Result<Reply, Refusal> {
        let id = text(params, "sessionId")?;
        let saved = load_session(id).map_err(|error| Refusal::no_session(id, format!("{error:#}")))?;
        let folder = folder(params)?;
        if real(&folder) != real(&saved.cwd) {
            let why = format!("the session `{id}` works in {}", saved.cwd.display());
            return Err(Refusal::invalid(why));
        }
        let (start, choice) = starting(folder, params)?;
        if let Some(open) = self.sessions.remove(id) {
            open.session.end();
            open.link.close();
        }
        let editor = Arc::clone(&self.editor);
        let session = Session::saved(id.to_owned(), saved.cwd, editor, choice, request.clone(), shows);
        let session = Arc::new(session);
        let link = connect(&session, start);
        link.pass(UiAction::Open(id.to_owned()));
        self.sessions.insert(id.to_owned(), Open { session, link });
        Ok(Reply::BySession)
    }

    /// Hands the user's answer to the session that asked.
    fn answered(&self, id: &Value, result: Option<&Value>) {
        let Some((session, matter)) = self.editor.answered(id) else {
            return;
        };
        let Some(open) = self.sessions.get(&session) else {
            return;
        };
        let outcome = result.map(|result| &result["outcome"]);
        let option = outcome.and_then(|outcome| outcome["optionId"].as_str());
        for action in open.session.answered(matter, option) {
            open.pass(&session, action);
        }
    }
}

fn greeting(params: &Value) -> Value {
    let setup = json!([{
        "id": "setup", "name": "Set up ez", "description": "Choose a model and add its key, in a terminal",
        "type": "terminal", "args": ["--setup"],
    }]);
    let has_terminal = params["clientCapabilities"]["auth"]["terminal"] == json!(true);
    json!({
        "protocolVersion": VERSION,
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": { "image": false, "audio": false, "embeddedContext": true },
            "mcpCapabilities": { "http": true, "sse": false },
            "sessionCapabilities": { "list": {}, "resume": {}, "close": {} },
        },
        "agentInfo": { "name": "ezcode", "title": "ezCODE", "version": env!("CARGO_PKG_VERSION") },
        "authMethods": if has_terminal { setup } else { json!([]) },
    })
}

/// The folder a session works in.
fn folder(params: &Value) -> Result<PathBuf, Refusal> {
    let cwd = PathBuf::from(text(params, "cwd")?);
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(Refusal::invalid(format!(
            "{} is not a folder with a full path",
            cwd.display()
        )));
    }
    Ok(cwd)
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// What a session in this folder starts from: the user's settings, with the servers of the editor.
fn starting(cwd: PathBuf, params: &Value) -> Result<(Start, Choice), Refusal> {
    let loaded = load_config(user_config_path().as_deref(), &cwd);
    let loaded = loaded.map_err(|error| Refusal::failed(format!("{error:#}")))?;
    if !loaded.ignored.is_empty() {
        output::error_line(&format!("ez acp: {}", ignored_note(&loaded.ignored)));
    }
    let (saved, env) = (loaded.config, Environment::current());
    let mut cfg = saved.clone();
    cfg.mcp.extend(read_servers(params)?);
    let choice = Choice {
        mode: cfg.permissions.mode,
        model: ModelId {
            provider: cfg.provider.clone(),
            id: cfg.model.clone(),
        },
        models: ModelList::default(),
        providers: Providers::new(&cfg, env.clone()),
    };
    let start = Start {
        cfg,
        saved,
        cwd,
        env,
        opens_left: false,
        no_agents_md: false,
        reads_files: false,
    };
    Ok((start, choice))
}

fn connect(session: &Arc<Session>, start: Start) -> Arc<Link> {
    let hears = Arc::clone(session);
    Link::open(start, move |heard| hears.hear(heard), ez_server::host_here)
}

/// The saved sessions, the last used first, all of them or those of one folder.
fn list(params: &Value) -> Result<Value, Refusal> {
    let wanted = match params.get("cwd") {
        None | Some(Value::Null) => None,
        Some(_) => Some(real(Path::new(text(params, "cwd")?))),
    };
    let dir = ez_core::session_log::default_sessions_dir();
    let store = dir.and_then(|dir| SessionStore::open(dir).ok());
    let saved = store.map(|store| store.list()).unwrap_or_default().into_iter();
    let saved = saved.filter(|saved| saved.turns > 0);
    let saved = saved.filter(|saved| {
        wanted
            .as_ref()
            .is_none_or(|wanted| real(Path::new(&saved.cwd)) == *wanted)
    });
    let sessions = saved.map(|saved| {
        let at = ez_core::clock::rfc3339(saved.active_at);
        json!({ "sessionId": saved.id, "cwd": saved.cwd, "title": saved.title, "updatedAt": at })
    });
    Ok(json!({ "sessions": sessions.collect::<Vec<_>>() }))
}
