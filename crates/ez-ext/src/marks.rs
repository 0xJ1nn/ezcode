//! What a server and its tools looked like when the user said yes, and what is different now.

use std::collections::BTreeMap;

use ez_protocol::McpServer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::trust::USER_PLACE;

/// Whether the user has agreed to a server or tool, and what changed since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustStatus {
    /// Never agreed to before.
    New,
    /// Matches what was agreed to.
    Agreed,
    /// Differs from what was agreed to.
    Changed {
        /// Plain descriptions of every difference found.
        what: Vec<String>,
    },
}

/// Launch settings remembered before environment expansion. A project's values are kept as its file has them, since
/// a new value can change what a program does as much as a new argument. The user's own are kept by name only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchMark {
    /// Program path or name for stdio servers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Arguments passed to the program before expansion.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Environment variables configured for the server.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, Option<String>>,
    /// Address of a streamable HTTP server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// HTTP headers configured for the server.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, Option<String>>,
}

impl LaunchMark {
    /// Builds the mark of an unexpanded server definition that comes from `place`.
    pub fn from_server(place: &str, server: &McpServer) -> Self {
        let kept = |all: &BTreeMap<String, String>| {
            all.iter()
                .map(|(name, value)| (name.clone(), (place != USER_PLACE).then(|| value.clone())))
                .collect()
        };
        Self {
            command: server.command.clone(),
            args: server.args.clone(),
            env: kept(&server.env),
            url: server.url.clone(),
            headers: kept(&server.headers),
        }
    }

    pub(crate) fn diff(&self, current: &Self) -> Vec<String> {
        let mut what = Vec::new();
        for (same, label) in [
            (self.command == current.command, "command changed"),
            (self.args == current.args, "arguments changed"),
            (self.env == current.env, "environment variables changed"),
            (self.url == current.url, "url changed"),
            (self.headers == current.headers, "headers changed"),
        ] {
            if !same {
                what.push(label.to_owned());
            }
        }
        what
    }
}

/// A tool's raw description and input schema as remembered when agreed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolMark {
    /// Raw description text as sent by the server.
    pub description: String,
    /// JSON Schema of the tool's arguments.
    pub schema: Value,
    /// Whether the server marks the tool as read-only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
}

pub(crate) fn status_from_diff(what: Vec<String>) -> TrustStatus {
    if what.is_empty() {
        TrustStatus::Agreed
    } else {
        TrustStatus::Changed { what }
    }
}

pub(crate) fn diff_tools(agreed: &BTreeMap<String, ToolMark>, current: &BTreeMap<String, ToolMark>) -> Vec<String> {
    let mut what = Vec::new();
    for (name, mark) in current {
        match agreed.get(name) {
            None => what.push(format!("tool `{name}` was added")),
            Some(previous) => what.extend(diff_one_tool(name, previous, mark)),
        }
    }
    for name in agreed.keys() {
        if !current.contains_key(name) {
            what.push(format!("tool `{name}` was removed"));
        }
    }
    what
}

pub(crate) fn diff_one_tool(name: &str, previous: &ToolMark, current: &ToolMark) -> Vec<String> {
    let mut what = Vec::new();
    if previous.description != current.description {
        what.push(format!("tool `{name}` changed its description"));
    }
    if previous.schema != current.schema {
        what.push(format!("tool `{name}` changed its input schema"));
    }
    if previous.read_only != current.read_only {
        what.push(format!("tool `{name}` changed its read-only annotation"));
    }
    what
}
