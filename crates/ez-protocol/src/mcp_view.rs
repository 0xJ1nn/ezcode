//! The MCP servers of a folder as a window shows them, and what it can ask about them.

use serde::{Deserialize, Serialize};

/// Where a server definition came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Declared in the user's own config file.
    User,
    /// Declared in a project's `.mcp.json`.
    Project,
}

/// Current lifecycle state of one MCP connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// One server in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpRow {
    /// Its name.
    pub name: String,
    /// Where it is written down.
    pub source: Source,
    /// Its program and arguments, or its address.
    pub reached: String,
    /// The variables or headers it is given, by name. Their values stay with the server process.
    pub given: Vec<String>,
    /// What it is doing.
    pub status: ServerStatus,
}

/// A tool of a server that was started for a look.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolRow {
    /// Its name.
    pub name: String,
    /// What the server says it is for.
    pub description: String,
}

/// What a window wants to know or do about the servers of a folder. Names are those of the servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpAsk {
    /// List them, and tell the window each time one changes, until it leaves.
    List,
    /// The window does not show them any more.
    Leave,
    /// Start one for a look at its tools, and end it again.
    Look(String),
    /// Say yes to one with the tools of the last look.
    Allow(String),
    /// Take the yes back.
    Forget(String),
    /// Sign in to one in the browser.
    SignIn(String),
    /// The address the browser ended at, for a browser on another computer.
    Landed(String),
    /// Stop waiting for the sign-in.
    StopSignIn,
    /// Delete the sign-in to one.
    SignOut(String),
}

/// What a window hears about the servers of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpNews {
    /// All of them, and what is wrong with how they are written down.
    List {
        /// The servers, the user's own first.
        servers: Vec<McpRow>,
        /// What keeps others from the list.
        problems: Vec<String>,
    },
    /// What a look at one has found.
    Found {
        /// Its name.
        name: String,
        /// Its tools.
        tools: Vec<McpToolRow>,
        /// What is different from what the user agreed to before.
        changed: Vec<String>,
    },
    /// The page to sign in to one is ready to be opened.
    SignInPage {
        /// Its name.
        name: String,
        /// The address of the page.
        page: String,
    },
    /// The user is signed in to the one of this name.
    SignedIn(String),
    /// The sign-in to one is deleted from this computer.
    SignedOut {
        /// Its name.
        name: String,
        /// What the user should know when the server could not end it.
        note: Option<String>,
    },
    /// What was asked about one did not work.
    Failed {
        /// Its name.
        name: String,
        /// Why not.
        why: String,
    },
}
