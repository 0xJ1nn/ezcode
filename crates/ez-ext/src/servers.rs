//! Supervising all configured MCP servers and exposing their ready tools.

use std::sync::Arc;
use std::time::Duration;

use ez_protocol::Guests;
use ez_tools::OutsideTools;
use tokio::sync::watch;

use crate::connection::Connection;
use crate::expand::expand_text;
use crate::ground::{Ground, ServerEntry};
use crate::marks::TrustStatus;
use crate::sign_in::kept::{SignIns, name};
use crate::tool::McpTool;
use crate::trust::{Source, Trust, place_key};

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

/// Current lifecycle state of one MCP connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerStatus {
    /// Project server has not been approved by the user yet.
    WaitingForYes,
    /// The server lets nobody in who has not signed in.
    NeedsSignIn,
    /// Connecting, waiting to retry, or listing tools.
    Starting,
    /// Connected and offering approved tools.
    Ready {
        /// Number of tools ready to call.
        tools: usize,
    },
    /// The last try failed, and the next one comes by itself.
    Retrying {
        /// Reason the last try failed.
        why: String,
    },
    /// Launch settings or tool definitions differ from what was approved.
    Changed,
    /// Not running, with the reason why.
    Stopped {
        /// Plain reason for stopping or failing to start.
        why: String,
    },
    /// Disabled in configuration.
    Disabled,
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
pub struct Servers {
    servers: Vec<ManagedServer>,
    trust: Trust,
    sign_ins: SignIns,
    changed: watch::Receiver<u64>,
}

impl Servers {
    /// Starts all servers, each in a task of its own, and returns at once.
    pub fn open(list: Vec<ServerEntry>, ground: &Ground) -> Self {
        let (tell, changed) = watch::channel(0_u64);
        let start = |entry: ServerEntry| ManagedServer {
            place: place_key(entry.source, &ground.folder),
            sign_in: address(&entry, ground),
            connection: Connection::spawn(ground.spec(entry.clone()), tell.clone()),
            entry,
        };
        Self {
            servers: list.into_iter().map(start).collect(),
            trust: ground.trust.clone(),
            sign_ins: ground.sign_ins.clone(),
            changed,
        }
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
            for tool in snapshot.tools {
                let wrapped = McpTool::new(server.entry.name.clone(), tool, server.connection.watch());
                let _ = tools.add(Arc::new(wrapped));
            }
        }
        tools
    }

    /// Waits until no server is starting any more, which `limits.start` bounds for each try.
    pub async fn ready(&self) {
        let mut changed = self.changed.clone();
        let starting = |server: &ManagedServer| matches!(server.connection.snapshot().status, ServerStatus::Starting);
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
