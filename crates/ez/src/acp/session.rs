//! One session as its editor sees it: what is chosen for it, and the prompt that still waits for its end.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_protocol::{ApprovalReply, PermissionMode, SessionAction};
use serde_json::{Value, json};

use super::editor::{Editor, Matter};
use super::options::{Choice, read_mode};
use super::rpc::Refusal;

pub(super) struct Session {
    pub(super) id: String,
    pub(super) cwd: PathBuf,
    pub(super) editor: Arc<Editor>,
    pub(super) state: Mutex<State>,
}

pub(super) struct State {
    pub(super) choice: Choice,
    /// The skills and commands the user can name.
    pub(super) commands: Vec<(String, String)>,
    pub(super) opening: Opening,
    pub(super) prompt: Option<Prompt>,
    /// The calls without a result yet, by their id: the tool, and what it works on.
    pub(super) calls: BTreeMap<String, (String, String)>,
    /// The request that asks about a call, and the one that asks about a plan.
    pub(super) asks: Option<u64>,
    pub(super) asks_plan: Option<(u64, String)>,
    /// A plan that waits for the user.
    pub(super) plan: Option<(String, String)>,
    /// The last thing that went wrong while it was opened.
    pub(super) trouble: Option<String>,
}

/// Whether the editor knows the session yet.
#[derive(PartialEq)]
pub(super) enum Opening {
    /// This request waits for it, and for its conversation when that is to be shown.
    Asked {
        request: Value,
        shows: bool,
    },
    /// It could not be opened.
    Failed,
    Done,
}

/// A message the editor waits to hear the end of.
pub(super) struct Prompt {
    pub(super) request: Value,
    pub(super) text: String,
    pub(super) stage: Stage,
    pub(super) end: End,
    pub(super) is_cancelled: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    /// On its way.
    Sent,
    /// Behind the turn of another window.
    Queued,
    Running,
}

/// How a turn ended, as far as is known.
pub(super) enum End {
    Done,
    TooLong,
    Stopped,
    Refused(Refusal),
}

impl Session {
    /// A session that has not begun. Its editor knows it once it has the answer of [`Session::known`].
    pub(super) fn new(id: String, cwd: PathBuf, editor: Arc<Editor>, choice: Choice) -> Self {
        Self::with(id, cwd, editor, choice, Opening::Done)
    }

    /// A saved session that `request` opens.
    pub(super) fn saved(
        id: String,
        cwd: PathBuf,
        editor: Arc<Editor>,
        choice: Choice,
        request: Value,
        shows: bool,
    ) -> Self {
        Self::with(id, cwd, editor, choice, Opening::Asked { request, shows })
    }

    fn with(id: String, cwd: PathBuf, editor: Arc<Editor>, choice: Choice, opening: Opening) -> Self {
        let state = State {
            choice,
            commands: Vec::new(),
            opening,
            prompt: None,
            calls: BTreeMap::new(),
            asks: None,
            asks_plan: None,
            plan: None,
            trouble: None,
        };
        Self {
            id,
            cwd,
            editor,
            state: Mutex::new(state),
        }
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn update(&self, update: &Value) {
        self.editor.update(&self.id, update);
    }

    /// Answers the request for a new session.
    pub(super) fn known(&self, request: &Value) {
        let mut opened = self.lock().choice_now();
        opened["sessionId"] = json!(self.id);
        self.editor.answer(request, Ok(opened));
    }

    pub(super) fn is_open(&self) -> bool {
        self.lock().opening == Opening::Done
    }

    /// Takes a message, and says what to do with it.
    pub(super) fn prompt(&self, request: Value, text: String) -> Result<SessionAction, Refusal> {
        let mut state = self.lock();
        if state.prompt.is_some() {
            return Err(Refusal::invalid_request("the last prompt of this session still runs"));
        }
        state.prompt = Some(Prompt {
            request,
            text: text.clone(),
            stage: Stage::Sent,
            end: End::Done,
            is_cancelled: false,
        });
        Ok(SessionAction::Prompt(text))
    }

    /// Stops the prompt, and says how.
    pub(super) fn cancel(&self) -> Option<SessionAction> {
        let mut state = self.lock();
        if let Some((question, _)) = state.asks_plan.take() {
            self.editor.take_back(question);
            self.end_prompt(&mut state, End::Stopped);
            return None;
        }
        let prompt = state.prompt.as_mut()?;
        // Asked a second time, it does not wait for the server to say that it stopped.
        let waits_no_longer = std::mem::replace(&mut prompt.is_cancelled, true) || prompt.stage == Stage::Queued;
        let action = match prompt.stage {
            Stage::Queued => SessionAction::Unqueue(prompt.text.clone()),
            Stage::Sent | Stage::Running => SessionAction::Cancel,
        };
        if waits_no_longer {
            self.end_prompt(&mut state, End::Stopped);
        }
        Some(action)
    }

    /// The editor closed it. Nothing is asked any more, and the prompt ends here.
    pub(super) fn end(&self) {
        let mut state = self.lock();
        let plan = state.asks_plan.take().map(|(question, _)| question);
        for question in state.asks.take().into_iter().chain(plan) {
            self.editor.take_back(question);
        }
        self.end_prompt(&mut state, End::Stopped);
    }

    /// Takes a mode the editor chose.
    pub(super) fn choose_mode(&self, id: &str) -> Result<SessionAction, Refusal> {
        let mode = read_mode(id).ok_or_else(|| Refusal::invalid(format!("there is no mode `{id}`")))?;
        self.lock().choice.mode = mode;
        Ok(SessionAction::SetMode(mode))
    }

    /// Takes the value of an option the editor chose.
    pub(super) fn choose(&self, option: &str, value: &str) -> Result<SessionAction, Refusal> {
        match option {
            "mode" => self.choose_mode(value),
            "model" => {
                let mut state = self.lock();
                let model = state.choice.read_model(value);
                let model = model.ok_or_else(|| Refusal::invalid(format!("there is no model `{value}` to choose")))?;
                state.choice.model = model.clone();
                Ok(SessionAction::SwitchModel(model))
            }
            _ => Err(Refusal::invalid(format!("there is no option `{option}`"))),
        }
    }

    /// The options as they are now.
    pub(super) fn options(&self) -> Value {
        json!({ "configOptions": self.lock().choice.options() })
    }

    /// Takes the user's answer to a question, and says what follows. No answer is a no.
    pub(super) fn answered(&self, matter: Matter, option: Option<&str>) -> Vec<SessionAction> {
        let mut state = self.lock();
        match matter {
            Matter::Call(number) => {
                state.asks = None;
                let reply = match option {
                    Some("once") => ApprovalReply::AllowOnce,
                    Some("always") => ApprovalReply::AllowAlways,
                    Some(_) | None => ApprovalReply::Deny,
                };
                vec![SessionAction::Approve(number, reply)]
            }
            Matter::Plan(plan) => {
                state.asks_plan = None;
                let mode = match option {
                    Some("build") => PermissionMode::Build,
                    Some("auto") => PermissionMode::Auto,
                    Some(_) | None => {
                        self.end_prompt(&mut state, End::Done);
                        return Vec::new();
                    }
                };
                if let Some(prompt) = &mut state.prompt {
                    prompt.stage = Stage::Sent;
                }
                vec![SessionAction::SetMode(mode), SessionAction::BuildPlan(plan)]
            }
        }
    }

    pub(super) fn end_prompt(&self, state: &mut State, end: End) {
        let Some(prompt) = state.prompt.take() else {
            return;
        };
        let stopped = |why: &str| Ok(json!({ "stopReason": why }));
        let result = match end {
            _ if prompt.is_cancelled => stopped("cancelled"),
            End::Stopped => stopped("cancelled"),
            End::Done => stopped("end_turn"),
            End::TooLong => stopped("max_tokens"),
            End::Refused(refusal) => Err(refusal),
        };
        self.editor.answer(&prompt.request, result);
    }
}

impl State {
    pub(super) fn choice_now(&self) -> Value {
        json!({ "configOptions": self.choice.options(), "modes": self.choice.modes() })
    }

    /// The prompt never became a turn, for this reason.
    pub(super) fn ends(&mut self, end: End) {
        if let Some(prompt) = &mut self.prompt {
            prompt.stage = Stage::Running;
            prompt.end = end;
        }
    }

    /// The turn that runs may end like this. When it is that of another window, nobody here waits for it.
    pub(super) fn ends_running(&mut self, end: End) {
        if let Some(prompt) = self.prompt.as_mut().filter(|prompt| prompt.stage == Stage::Running) {
            prompt.end = end;
        }
    }
}
