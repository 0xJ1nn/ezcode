//! What all servers of a session have in common, and a first look at one of them.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ez_protocol::{Environment, McpServer};
use tokio::sync::watch;

use crate::connection::{ConnectionSpec, SHUTDOWN_GRACE};
use crate::handler::{McpHandler, tool_mark};
use crate::launch::{ConnectError, start_and_list};
use crate::marks::{ToolMark, TrustStatus};
use crate::servers::ConnectionLimits;
use crate::sign_in::kept::SignIns;
use crate::trust::{Source, Trust, TrustError, place_key};

/// One MCP server as the user or a project named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerEntry {
    /// Its name.
    pub name: String,
    /// Whether it comes from the user's config or the project's `.mcp.json`.
    pub source: Source,
    /// How it is reached, before variables are filled in.
    pub config: McpServer,
}

/// Where servers run and what they are held to.
#[derive(Debug, Clone)]
pub struct Ground {
    /// What the user agreed to.
    pub trust: Trust,
    /// Where the user has signed in.
    pub sign_ins: SignIns,
    /// Times, tries and sizes.
    pub limits: ConnectionLimits,
    /// The variables programs start with and `${VAR}` is filled in from.
    pub env: Environment,
    /// The folder of the project. Programs start in it.
    pub folder: PathBuf,
    /// The folder for what servers print and for answers that are too large.
    pub logs: PathBuf,
}

/// What a server offers when it is started for a look.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Its tools.
    pub tools: BTreeMap<String, ToolMark>,
    /// What is different from what the user agreed to before. Empty the first time.
    pub changed: Vec<String>,
}

impl Ground {
    /// Whether the user has agreed to this server as it is written now.
    pub fn agreed(&self, entry: &ServerEntry) -> TrustStatus {
        self.trust.check_launch(&self.place(entry), &entry.name, &entry.config)
    }

    /// Starts a server, asks for its tools and ends it. Nothing is agreed to by that.
    pub async fn look(&self, entry: &ServerEntry) -> Result<Found, ConnectError> {
        let spec = self.spec(entry.clone());
        let handler = McpHandler {
            progress: Arc::default(),
            list_dirty: Arc::new(AtomicBool::new(false)),
            changed: watch::channel(0).0,
        };
        let (mut running, listed) = start_and_list(&spec, handler).await?;
        let _ = running.close_with_timeout(SHUTDOWN_GRACE).await;
        let tools: BTreeMap<String, ToolMark> = listed
            .iter()
            .map(|tool| (tool.name.to_string(), tool_mark(tool)))
            .collect();
        let mut changed = Vec::new();
        for status in [
            self.agreed(entry),
            self.trust.check_tools(&spec.place, &entry.name, &tools),
        ] {
            if let TrustStatus::Changed { what } = status {
                changed.extend(what);
            }
        }
        Ok(Found { tools, changed })
    }

    /// Keeps the user's yes to a server as it is written now, and to the tools they were shown.
    pub fn agree(&self, entry: &ServerEntry, found: Found) -> Result<(), TrustError> {
        self.trust
            .agree(&self.place(entry), &entry.name, &entry.config, found.tools)
    }

    /// Takes the user's yes back.
    pub fn forget(&self, entry: &ServerEntry) -> Result<(), TrustError> {
        self.trust.remove(&self.place(entry), &entry.name)
    }

    fn place(&self, entry: &ServerEntry) -> String {
        place_key(entry.source, &self.folder)
    }

    pub(crate) fn spec(&self, entry: ServerEntry) -> ConnectionSpec {
        ConnectionSpec {
            place: self.place(&entry),
            log_path: self.logs.join(format!("{}.log", file_stem(&entry.name))),
            overflow_dir: self.logs.join("overflow"),
            name: entry.name,
            source: entry.source,
            config: entry.config,
            trust: self.trust.clone(),
            sign_ins: self.sign_ins.clone(),
            limits: self.limits.clone(),
            env: self.env.clone(),
            folder: self.folder.clone(),
        }
    }
}

fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "server".to_owned()
    } else {
        cleaned
    }
}
