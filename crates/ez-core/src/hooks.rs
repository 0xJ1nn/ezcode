//! The moments of a session at which commands of the user's own have a word.

use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use ez_models::{Message, ToolCall};
use ez_protocol::{ModelId, PermissionMode, ToolResult};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::session::Session;

/// What is happening.
#[derive(Debug, Clone, Copy)]
pub enum Moment<'a> {
    /// The first message of a session is on its way.
    SessionStart {
        /// Whether the session was there before and has been opened again.
        again: bool,
    },
    /// A tool is about to run.
    BeforeTool(HeardCall<'a>),
    /// A tool has run.
    AfterTool(HeardCall<'a>, &'a Value),
    /// The model has nothing more to do.
    Stop {
        /// Whether a hook has already kept this turn going.
        again: bool,
        /// The last thing the model said.
        said: &'a str,
    },
}

/// A call as a hook hears of it.
#[derive(Debug, Clone, Copy)]
pub struct HeardCall<'a> {
    /// Its id.
    pub id: &'a str,
    /// The tool's name.
    pub name: &'a str,
    /// Its arguments.
    pub input: &'a Value,
}

/// Where it is happening.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// The session.
    pub session_id: &'a str,
    /// The project's folder.
    pub cwd: &'a Path,
    /// The model at work.
    pub model: &'a ModelId,
    /// How much it may do by itself.
    pub mode: PermissionMode,
}

/// What the hooks of a moment said, taken together. The default lets everything go on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Word {
    /// Why the tool may not run, or why the turn may not end yet.
    pub stop: Option<String>,
    /// Why the user has to be asked first, whatever the mode says.
    pub ask: Option<String>,
    /// What the model reads in addition.
    pub add: Vec<String>,
    /// Whether the whole turn ends here.
    pub end: bool,
}

/// A word that is still being waited for.
pub type Hearing<'a> = Pin<Box<dyn Future<Output = Word> + Send + 'a>>;

/// Runs the hooks. What goes wrong with one of them it tells the user itself.
pub trait HookRunner: Send + Sync {
    /// Runs every hook for this moment and waits for what they say. Dropping it ends them.
    fn run<'a>(&'a self, scene: Scene<'a>, moment: Moment<'a>) -> Hearing<'a>;
}

/// The hooks of a session, and what they said that the model has not read yet.
#[derive(Default)]
pub(crate) struct Listening {
    pub(crate) runner: Option<Arc<dyn HookRunner>>,
    /// Whether the session's start is over.
    started: bool,
    /// Whether the session was opened again.
    pub(crate) again: bool,
    notes: Vec<String>,
    ends: bool,
}

impl Session {
    /// Gives the session its hooks. They hear of everything from its next turn on.
    pub fn set_hooks(&mut self, runner: Option<Arc<dyn HookRunner>>) {
        self.listening.runner = runner;
    }

    /// Lets the hooks speak. `None` without hooks, or when the user stopped the turn meanwhile.
    pub(crate) async fn hear(&mut self, moment: Moment<'_>, cancel: &CancellationToken) -> Option<Word> {
        let runner = self.listening.runner.clone()?;
        let scene = Scene {
            session_id: &self.id,
            cwd: &self.cwd,
            model: &self.model,
            mode: self.controls.rules().mode,
        };
        let word = tokio::select! {
            biased;
            () = cancel.cancelled() => return None,
            word = runner.run(scene, moment) => word,
        };
        self.listening.ends |= word.end;
        Some(word)
    }

    /// Tells the hooks that the session starts. What they add becomes part of its instructions.
    pub(crate) async fn hear_start(&mut self, cancel: &CancellationToken) {
        self.listening.notes.clear();
        self.listening.ends = false;
        if self.listening.started {
            return;
        }
        let again = self.listening.again;
        let Some(word) = self.hear(Moment::SessionStart { again }, cancel).await else {
            // Without hooks there is nothing to hear later either; a stopped turn tries again.
            self.listening.started = self.listening.runner.is_none();
            return;
        };
        self.listening.started = true;
        if word.add.is_empty() {
            return;
        }
        let more = word.add.join("\n\n");
        match self.messages.first_mut() {
            Some(Message::System { text }) => *text = format!("{text}\n\n{more}"),
            _ => self.messages.insert(0, Message::System { text: more }),
        }
        self.counted = None;
    }

    /// Asks the hooks whether the turn may end. True when one of them keeps it going.
    pub(crate) async fn hear_stop(&mut self, again: bool, said: &str, cancel: &CancellationToken) -> bool {
        let Some(word) = self.hear(Moment::Stop { again, said }, cancel).await else {
            return false;
        };
        self.listening.notes.extend(word.add);
        self.listening.notes.extend(word.stop);
        !self.hooks_end() && self.read_hook_notes()
    }

    /// Lets the hooks speak before a call. `Err` when it may not run, else why the user has to be asked.
    pub(crate) async fn hear_before(
        &mut self,
        call: &ToolCall,
        cancel: &CancellationToken,
    ) -> Result<Option<String>, String> {
        let Some(word) = self.hear(Moment::BeforeTool(heard(call)), cancel).await else {
            return Ok(None);
        };
        self.listening.notes.extend(word.add);
        match word.stop {
            Some(why) => Err(why),
            None => Ok(word.ask),
        }
    }

    /// Lets the hooks speak after a call that ran.
    pub(crate) async fn hear_after(&mut self, call: &ToolCall, result: &ToolResult, cancel: &CancellationToken) {
        let output = match result {
            ToolResult::Ok { output } => output,
            ToolResult::Pictures { text, .. } => &text.as_str().into(),
            ToolResult::Error { .. } => return,
        };
        if let Some(word) = self.hear(Moment::AfterTool(heard(call), output), cancel).await {
            self.listening.notes.extend(word.add);
            self.listening.notes.extend(word.stop);
        }
    }

    /// Whether a hook has ended the turn.
    pub(crate) fn hooks_end(&self) -> bool {
        self.listening.ends
    }

    /// Moves what the hooks said into the conversation, and says whether there was anything.
    pub(crate) fn read_hook_notes(&mut self) -> bool {
        let notes = std::mem::take(&mut self.listening.notes);
        if notes.is_empty() {
            return false;
        }
        self.say(&format!("From a hook: {}", notes.join("\n\n")), Vec::new());
        true
    }
}

fn heard(call: &ToolCall) -> HeardCall<'_> {
    HeardCall {
        id: &call.call_id,
        name: &call.name,
        input: &call.input,
    }
}
