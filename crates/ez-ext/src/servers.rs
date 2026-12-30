//! Supervising all configured MCP servers and exposing their ready tools.

use std::sync::Arc;
use std::time::Duration;

use ez_protocol::{Guests, ServerStatus, Source};
use ez_tools::OutsideTools;
use tokio::sync::watch;

use crate::connection::Connection;
use crate::expand::expand_text;
use crate::ground::{Ground, ServerEntry};
use crate::marks::TrustStatus;
use crate::sign_in::kept::{SignIns, name};
use crate::tool::McpTool;
use crate::trust::{Trust, place_key};

const DEFAULT_BACKOFF_SECONDS: [u64; 5] = [1, 2, 4, 8, 16];

/// Timing, retry and memory limits applied to one MCP connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionLimits {
    /// Maximum time allowed for starting a server and listing its tools.
    pub start: Option<Duration>,
    /// Maximum silence allowed during a tool call before ending it.
    pub silence: Option<Duration>,
    /// Reconnect attempts after a lost connection; `None` keeps retrying.
    pub tries: Option<u32>,
    /// Maximum bytes of a tool answer kept in memory; `None` keeps all bytes.
    pub size: Option<usize>,
    /// Delays before consecutive retries, capped at the last entry.
    pub backoff: Vec<Duration>,
}

impl From<&Guests> for ConnectionLimits {
    fn from(guests: &Guests) -> Self {
        Self {
            start: guests.start.map(Duration::from_secs),
            silence: guests.time.map(Duration::from_secs),
            tries: guests.tries,
            size: guests.size.and_then(|bytes| usize::try_from(bytes).ok()),
            backoff: DEFAULT_BACKOFF_SECONDS.into_iter().map(Duration::from_secs).collect(),
        }
    }
}

/// Snapshot of one server's name, source and current state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    /// Name of the server.
    pub name: String,
    /// Where the server definition came from.
    pub source: Source,
    /// Current state of the server.
    pub state: ServerStatus,
}

struct ManagedServer {
    entry: ServerEntry,
    /// Where the user's yes to it is kept.
    place: String,
    /// How the sign-in for its address is called.
    sign_in: Option<String>,
    connection: Connection,
}

/// Running pool of MCP server connections.
#[derive(Clone)]
pub struct Servers {
    servers: Vec<Arc<ManagedServer>>,
    trust: Trust,
    sign_ins: SignIns,
    changed: watch::Sender<u64>,
}

impl Servers {
    /// Starts all servers, each in a task of its own, and returns at once.
    pub fn open(list: Vec<ServerEntry>, ground: &Ground) -> Self {
        let none = Self {
            servers: Vec::new(),
            trust: ground.trust.clone(),
            sign_ins: ground.sign_ins.clone(),
            changed: watch::channel(0).0,
        };
        none.changed_to(list, ground)
    }

    /// The servers of another list. One that is in both goes on as it is; one that is only in the old list ends
    /// when nobody holds that any more.
    pub fn changed_to(&self, list: Vec<ServerEntry>, ground: &Ground) -> Self {
        let ground = Ground {
            trust: self.trust.clone(),
            sign_ins: self.sign_ins.clone(),
            ..ground.clone()
        };
        let start = |entry: ServerEntry| {
            let running = self.servers.iter().find(|server| server.entry == entry);
            running.map_or_else(
                || {
                    Arc::new(ManagedServer {
                        place: place_key(entry.source, &ground.folder),
                        sign_in: address(&entry, &ground),
                        connection: Connection::spawn(ground.spec(entry.clone()), self.changed.clone()),
                        entry,
                    })
                },
                Arc::clone,
            )
        };
        Self {
            servers: list.into_iter().map(start).collect(),
            ..self.clone()
        }
    }

    /// Hears each time a server changes what it is doing.
    pub fn watch(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Reads again what the user agreed to and where they signed in. Starts the servers that is about, and ends those
    /// the user took a yes back from.
    pub fn look_again(&self) {
        let (agreed, signed) = (self.trust.reload(), self.sign_ins.changed());
        for server in &self.servers {
            let status = server.connection.snapshot().status;
            let waited = matches!(status, ServerStatus::WaitingForYes | ServerStatus::Changed);
            let other_key = server.sign_in.as_ref().is_some_and(|name| signed.contains(name));
            if (agreed && (waited || self.is_taken_back(server))) || other_key {
                server.connection.expect();
            }
        }
    }

    fn is_taken_back(&self, server: &ManagedServer) -> bool {
        let entry = &server.entry;
        entry.source == Source::Project
            && self.trust.check_launch(&server.place, &entry.name, &entry.config) == TrustStatus::New
    }

    /// Returns all tools from servers that are ready and approved right now.
    pub fn tools(&self) -> OutsideTools {
        let mut tools = OutsideTools::default();
        for server in &self.servers {
            let snapshot = server.connection.snapshot();
            if !matches!(snapshot.status, ServerStatus::Ready { .. }) {
                continue;
            }
            let Some(live) = snapshot.live else {
                continue;
            };
            for tool in snapshot.tools {
                let wrapped = McpTool::new(server.entry.name.clone(), tool, Arc::clone(&live));
                let _ = tools.add(Arc::new(wrapped));
            }
        }
        tools
    }

    /// Waits until no server is starting any more, which `limits.start` bounds for each try.
    pub async fn ready(&self) {
        let mut changed = self.watch();
        let starting =
            |server: &Arc<ManagedServer>| matches!(server.connection.snapshot().status, ServerStatus::Starting);
        while self.servers.iter().any(starting) {
            if changed.changed().await.is_err() {
                return;
            }
        }
    }

    /// Returns the current state of every configured server.
    pub fn states(&self) -> Vec<ServerState> {
        self.servers
            .iter()
            .map(|server| ServerState {
                name: server.entry.name.clone(),
                source: server.entry.source,
                state: server.connection.snapshot().status,
            })
            .collect()
    }
}

fn address(entry: &ServerEntry, ground: &Ground) -> Option<String> {
    let url = expand_text(entry.config.url.as_deref()?, &ground.env).ok()?;
    Some(name(&url))
}
