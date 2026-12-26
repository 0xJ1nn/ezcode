//! What the screen asks the host to do, and what the host tells the screen.

use ez_core::{ApprovalReply, PermissionMode, Setting};
use ez_models::{Catalog, Effort, KeyCheck};
use ez_protocol::{Event as CoreEvent, ModelId};
use serde::{Deserialize, Serialize};

use crate::store::{FileDiff, PendingApproval, RewindPoint, SavedSession};

/// Something the user wants done outside the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAction {
    /// Something for one session, by its id. The first one starts the session.
    Session(String, SessionAction),
    /// Open a saved session.
    Open(String),
    /// Stop working on a session whose tab was closed.
    Close(String),
    /// What is written in the prompt of a session and not sent yet.
    Draft(String, String),
    /// Apply settings now and keep them in the user's config file.
    Save(Vec<Setting>),
    /// Store a provider API key in the OS keychain.
    SaveKey {
        /// Provider identifier.
        provider: String,
        /// Secret key text.
        key: String,
    },
    /// Ask a provider whether it takes a key, before the key is saved.
    CheckKey {
        /// Tells this check from the ones before it.
        number: u64,
        /// Provider identifier.
        provider: String,
        /// Where it answers, when the user has just written that and it is not saved yet.
        address: Option<String>,
        /// Secret key text.
        key: String,
    },
    /// Open a page in the browser.
    OpenPage(String),
    /// Copy a saved session into a new one.
    ForkSession(String),
    /// Delete a saved session.
    DeleteSession(String),
    /// Put text on the clipboard.
    Copy(String),
    /// Name the image on the clipboard in the prompt.
    PasteImage,
    /// Refresh terminal, config, tool, and key diagnostics.
    RerunDoctor,
}

/// Something the user wants one session to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionAction {
    /// Send a message.
    Prompt(String),
    /// Have the running turn read this before its next step.
    Steer(String),
    /// Stop the step the turn is in and have it read this at once.
    SteerNow(String),
    /// Send this once the turn has ended.
    Queue(String),
    /// Forget a message that waits for the turn to end.
    Unqueue(String),
    /// Run a command the user typed, for the model to see.
    Run(String),
    /// List the project's files.
    ListFiles,
    /// Answer the question with this number.
    Approve(u64, ApprovalReply),
    /// Try the failed turn again, without sending anything new.
    Retry,
    /// Stop the running turn.
    Cancel,
    /// Stop the running turn and forget everything that waits for its end.
    StopAll,
    /// Work out what the session changed, file by file.
    ListChanges,
    /// Work out what going back to each turn would do.
    ListRewind,
    /// Go back to the end of a turn, files and conversation.
    RewindTo(u64),
    /// Talk to another model from the next request on.
    SwitchModel(ModelId),
    /// Change what is asked about, from the next tool call on.
    SetMode(PermissionMode),
    /// Turn the sandbox for commands on or off, from the next tool call on.
    SetSandbox(bool),
    /// Change how hard the model thinks, from its next step on.
    SetEffort(Effort),
    /// Replace the conversation with a summary of it.
    Compact,
}

impl SessionAction {
    /// What a message starts when nothing runs: a turn, or a command when it begins with `!`.
    pub fn from_message(text: String) -> Self {
        match own_command(&text) {
            Some(command) => Self::Run(command.to_owned()),
            None => Self::Prompt(text),
        }
    }
}

/// The command in a message that begins with `!`.
pub(super) fn own_command(text: &str) -> Option<&str> {
    let command = text.strip_prefix('!')?.trim();
    (!command.is_empty()).then_some(command)
}

/// Where a session stands, beyond what its events say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    /// How long the running turn has taken so far. `None` when no turn runs.
    pub turn_ms: Option<u64>,
    /// The question it waits on.
    pub ask: Option<PendingApproval>,
    /// Messages that go when the turn ends.
    pub queue: Vec<String>,
    /// What it may do without asking.
    pub mode: PermissionMode,
    /// What was being written for it.
    pub draft: String,
}

/// News from the host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiUpdate {
    /// Something happened in a session.
    Event(CoreEvent),
    /// The session with this id waits for an answer.
    Ask(String, PendingApproval),
    /// The open question of the session with this id was answered, or no longer matters.
    Answered(String),
    /// The messages that go when the turn of the session with this id ends.
    Queue(String, Vec<String>),
    /// What the session with this id may do without asking.
    Mode(String, PermissionMode),
    /// Sessions of this folder that went on after their window was closed.
    Left(Vec<String>),
    /// A line for the transcript of the session with this id.
    Notice(String, String),
    /// The session with this id could not be opened; close its tab.
    CloseTab(String),
    /// What the session with this id changed.
    Changes(String, Vec<FileDiff>),
    /// The files of the project the session with this id works in.
    ProjectFiles(String, Vec<String>),
    /// The skills the user can name, as `/name` and what each is for: those of the session with this id, or
    /// those of the folder new sessions start in.
    Skills(Option<String>, Vec<(String, String)>),
    /// A message the session with this id could not send.
    GiveBack(String, String),
    /// The session with this id needs a key for its provider, or first an address.
    NoKey {
        /// The session's id.
        session_id: String,
        /// The provider it cannot reach yet.
        provider: String,
        /// The same, as the session says it when there is no place to ask for the key.
        message: String,
    },
    /// The image on the clipboard, saved to this file. Said by the window's own process.
    #[serde(skip)]
    PastedImage(String),
    /// A copy of a session was made, with this id.
    Forked(String),
    /// The branch the session with this id works on.
    Branch(String, Option<String>),
    /// The turns the session with this id can go back to, oldest first.
    RewindPoints(String, Vec<RewindPoint>),
    /// A session was opened; these are its events so far.
    Replay {
        /// The session's id.
        session_id: String,
        /// Its events, oldest first.
        events: Vec<CoreEvent>,
        /// Where it stands now.
        standing: Standing,
    },
    /// The saved sessions, the last used first.
    Sessions(Vec<SavedSession>),
    /// Whether a background server runs the sessions. Said by the window's own process.
    #[serde(skip)]
    Background(bool),
    /// Refreshed `ez doctor` rows. They are about this terminal, so they stay in its process.
    #[serde(skip)]
    DoctorRows(Vec<(String, String, &'static str, String)>),
    /// What a provider said about the key of the check with this number. Said by the window's own process.
    #[serde(skip)]
    KeyChecked(u64, KeyCheck),
    /// Refreshed model catalog. Every process reads it from the same file.
    #[serde(skip)]
    Catalog(Catalog),
    /// Top-right toast banner.
    Toast {
        /// Short toast headline.
        text: String,
        /// Optional second line of context.
        sub: Option<String>,
        /// True when displaying an error.
        error: bool,
    },
}
