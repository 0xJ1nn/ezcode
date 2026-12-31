//! The MCP servers of a session: which ones there are, and what the user has to hear of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_core::KeychainStore;
use ez_ext::{
    ConnectError, Ended, Found, Ground, PROJECT_MCP_FILE, ServerEntry, ServerState, Servers, SignIn, SignInError,
    SignIns, SkippedServer, Trust, TrustStatus, read_project_file,
};
use ez_protocol::{Config, Environment, Guests, McpRow, McpServer, ServerStatus, Source};
use ez_tools::OutsideTools;
use tokio::sync::watch;

/// The servers of one folder. None of them is started before the first message.
#[derive(Default)]
pub struct McpServers {
    own: Mutex<BTreeMap<String, McpServer>>,
    guests: Guests,
    folder: PathBuf,
    env: Environment,
    running: Mutex<Option<Opened>>,
    /// What the user was last told of each server.
    told: Mutex<BTreeMap<String, String>>,
}

impl std::fmt::Debug for McpServers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("McpServers")
    }
}

/// What `find` found, and the servers that were started from it.
#[derive(Clone)]
struct Opened {
    own: BTreeMap<String, McpServer>,
    list: Vec<ServerEntry>,
    problems: Vec<String>,
    servers: Option<Servers>,
}

impl McpServers {
    /// The servers `cfg` names, and those of the project in `folder`.
    pub fn new(cfg: &Config, folder: &Path, env: Environment) -> Self {
        Self {
            own: Mutex::new(cfg.mcp.clone()),
            guests: cfg.guests,
            folder: folder.to_path_buf(),
            env,
            ..Self::default()
        }
    }

    /// Goes on with these servers of the user's own, from the next time they are needed.
    pub fn change(&self, own: BTreeMap<String, McpServer>) {
        *lock(&self.own) = own;
    }

    /// Starts the servers the first time, and waits until each is there or has failed. Gives the lines the user
    /// has not read yet.
    pub async fn get_ready(&self) -> Vec<String> {
        let (opened, is_new) = self.open().await;
        let mut lines = if is_new { opened.problems } else { Vec::new() };
        if let Some(servers) = opened.servers {
            servers.ready().await;
            lines.extend(self.news(&servers));
        }
        lines
    }

    /// The servers as they are written down now, those the user has agreed to started. Says whether that is news.
    async fn open(&self) -> (Opened, bool) {
        let own = lock(&self.own).clone();
        let before = lock(&self.running).clone();
        if let Some(before) = before.as_ref().filter(|before| before.own == own) {
            before.servers.iter().for_each(Servers::look_again);
            return (before.clone(), false);
        }
        let mut here = self.find(&own).await;
        let servers = match self.ground(here.folder) {
            _ if here.list.is_empty() => None,
            Ok(ground) => Some(match before.and_then(|before| before.servers) {
                Some(running) => running.changed_to(here.list.clone(), &ground),
                None => Servers::open(here.list.clone(), &ground),
            }),
            Err(why) => {
                here.problems.push(why);
                None
            }
        };
        let opened = Opened {
            own,
            list: here.list,
            problems: here.problems,
            servers,
        };
        *lock(&self.running) = Some(opened.clone());
        (opened, true)
    }

    /// The tools that can be used now.
    pub fn tools(&self) -> OutsideTools {
        let running = lock(&self.running);
        let servers = running.as_ref().and_then(|opened| opened.servers.as_ref());
        servers.map(Servers::tools).unwrap_or_default()
    }

    /// Percent of the model's context window their definitions may take in a request.
    pub fn share(&self) -> Option<u32> {
        self.guests.share
    }

    /// What changed about each server since the user last heard of it. One that works says nothing.
    fn news(&self, servers: &Servers) -> Vec<String> {
        let mut told = lock(&self.told);
        let mut lines = Vec::new();
        for server in servers.states() {
            let line = match &server.state {
                ServerStatus::Ready { .. } | ServerStatus::Starting | ServerStatus::Disabled => {
                    told.remove(&server.name);
                    continue;
                }
                waits => format!("MCP server {}: {}", server.name, in_words(waits, &server.name)),
            };
            if told.insert(server.name, line.clone()).as_ref() != Some(&line) {
                lines.push(line);
            }
        }
        lines
    }

    /// Every server and what it is doing, once each is there or has failed, and what is wrong with the others.
    pub async fn rows(&self) -> (Vec<McpRow>, Vec<String>) {
        if let Some(servers) = self.open().await.0.servers {
            servers.ready().await;
        }
        self.rows_now().await
    }

    /// The same without waiting. Starts those the user has agreed to.
    pub async fn rows_now(&self) -> (Vec<McpRow>, Vec<String>) {
        let opened = self.open().await.0;
        let states = opened.servers.iter().flat_map(Servers::states);
        let row = |(entry, now): (ServerEntry, ServerState)| McpRow {
            reached: reached(&entry.config),
            given: given(&entry.config),
            status: now.state,
            source: entry.source,
            name: entry.name,
        };
        (opened.list.into_iter().zip(states).map(row).collect(), opened.problems)
    }

    /// Hears each time one of them changes what it is doing. `None` when there are none.
    pub(crate) async fn watch(&self) -> Option<watch::Receiver<u64>> {
        self.open().await.0.servers.as_ref().map(Servers::watch)
    }

    /// The server of this name.
    pub async fn named(&self, name: &str) -> Result<OneServer, String> {
        let own = lock(&self.own).clone();
        let here = self.find(&own).await;
        let known: Vec<&str> = here.list.iter().map(|entry| entry.name.as_str()).collect();
        let missing = if known.is_empty() {
            format!("no MCP server is set up here, in your config or in {PROJECT_MCP_FILE}")
        } else {
            format!("no MCP server is called {name}. There are: {}", known.join(", "))
        };
        let entry = here.list.into_iter().find(|entry| entry.name == name).ok_or(missing)?;
        let ground = self.ground(here.folder)?;
        Ok(OneServer { entry, ground })
    }

    /// All servers. A name in the user's config wins.
    async fn find(&self, own: &BTreeMap<String, McpServer>) -> Here {
        let named = |source| move |(name, config)| ServerEntry { name, source, config };
        let mut here = Here {
            list: own.clone().into_iter().map(named(Source::User)).collect(),
            folder: self.folder.clone(),
            problems: Vec::new(),
        };
        let folder = self.folder.clone();
        let file = match tokio::task::spawn_blocking(move || read_project_file(&folder)).await {
            Ok(Ok(file)) => file,
            Ok(Err(why)) => {
                here.problems.push(why.to_string());
                return here;
            }
            Err(why) => {
                here.problems.push(why.to_string());
                return here;
            }
        };
        if !file.folder.as_os_str().is_empty() {
            here.folder = file.folder;
        }
        let skipped = |server: SkippedServer| format!("MCP server {}: {}", server.name, server.reason);
        here.problems.extend(file.skipped.into_iter().map(skipped));
        for (name, config) in file.servers {
            if own.contains_key(&name) {
                here.problems.push(format!(
                    "MCP server {name}: your config has one of the same name, so the project's is not used"
                ));
            } else {
                here.list.push(named(Source::Project)((name, config)));
            }
        }
        here
    }

    fn ground(&self, folder: PathBuf) -> Result<Ground, String> {
        let state = ez_protocol::home::state_dir().ok_or("there is no home folder to keep your answers in")?;
        let place = state.join("ezcode").join("mcp");
        Ok(Ground {
            trust: Trust::open(place.join("allowed.json")).map_err(|error| error.to_string())?,
            sign_ins: SignIns::new(place.clone(), Arc::new(KeychainStore)),
            limits: (&self.guests).into(),
            env: self.env.clone(),
            folder,
            logs: place.join("logs"),
        })
    }
}

/// The servers one folder has.
struct Here {
    list: Vec<ServerEntry>,
    /// Where they start.
    folder: PathBuf,
    problems: Vec<String>,
}

/// One server, for the user to look at and to decide about.
#[derive(Debug)]
pub struct OneServer {
    entry: ServerEntry,
    ground: Ground,
}

impl OneServer {
    /// What starts it or where it is, then the variables or headers it is given, by name.
    pub fn reached(&self) -> String {
        let config = &self.entry.config;
        let given = given(config);
        if given.is_empty() {
            return reached(config);
        }
        format!("{}\nIt is given {}.", reached(config), given.join(", "))
    }

    /// Starts it for a look at its tools, and ends it.
    pub async fn look(&self) -> Result<Found, ConnectError> {
        self.ground.look(&self.entry).await
    }

    /// Whether the user has agreed to it as it is now. What stands in their own config needs no yes.
    pub fn is_allowed(&self) -> bool {
        self.entry.source == Source::User || self.ground.agreed(&self.entry) == TrustStatus::Agreed
    }

    /// Gets the page ready on which the user signs in to it.
    pub async fn sign_in(&self) -> Result<SignIn, SignInError> {
        self.ground.sign_in(&self.entry).await
    }

    /// Deletes the sign-in, and asks the server to end it.
    pub async fn sign_out(&self) -> Result<Ended, SignInError> {
        self.ground.sign_out(&self.entry).await
    }

    /// Keeps the user's yes to it and to the tools they were shown.
    pub fn agree(&self, found: Found) -> Result<(), String> {
        self.ground.agree(&self.entry, found).map_err(|error| error.to_string())
    }

    /// Takes the user's yes back.
    pub fn forget(&self) -> Result<(), String> {
        self.ground.forget(&self.entry).map_err(|error| error.to_string())
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The names of the variables and headers a server is given.
fn given(config: &McpServer) -> Vec<String> {
    config.env.keys().chain(config.headers.keys()).cloned().collect()
}

/// What a server is doing, for a terminal.
pub fn in_words(state: &ServerStatus, name: &str) -> String {
    match state {
        ServerStatus::WaitingForYes => format!("waits for your yes: ez mcp allow {name}"),
        ServerStatus::NeedsSignIn => format!("needs you to sign in: ez mcp login {name}"),
        ServerStatus::Starting => "is starting".to_owned(),
        ServerStatus::Ready { tools: 1 } => "ready, 1 tool".to_owned(),
        ServerStatus::Ready { tools } => format!("ready, {tools} tools"),
        ServerStatus::Changed => {
            format!("is not what you said yes to any more. To look at it again: ez mcp allow {name}")
        }
        ServerStatus::Retrying { why } => format!("could not start, trying again: {why}"),
        ServerStatus::Stopped { why } => format!("stopped: {why}"),
        ServerStatus::Disabled => "switched off".to_owned(),
    }
}

fn reached(server: &McpServer) -> String {
    match (&server.command, &server.url) {
        (Some(program), _) => std::iter::once(program)
            .chain(&server.args)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        (None, Some(address)) => address.clone(),
        (None, None) => String::new(),
    }
}
