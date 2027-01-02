//! What a session hears from the background server, and what its editor learns of it.

use ez_client::Heard;
use ez_client::reading::subject;
use ez_protocol::{ErrorCause, Event, ModelList, PendingApproval, PlanState, Standing, ToolResult, UiUpdate};
use serde_json::{Value, json};

use super::editor::Matter;
use super::rpc::Refusal;
use super::session::{End, Opening, Prompt, Session, Stage, State};
use super::words::{chunk, content, fenced, shows_change, updates};
use crate::output;

impl Session {
    /// Takes in what the server says.
    pub(super) fn hear(&self, heard: Heard) {
        let Heard::Update(update) = heard else {
            return;
        };
        let mut state = self.lock();
        match *update {
            UiUpdate::Event(event) => self.event(&mut state, &event),
            UiUpdate::Ask(_, ask) => self.ask(&mut state, &ask),
            UiUpdate::Answered(_) => state.asks.take().into_iter().for_each(|id| self.editor.take_back(id)),
            UiUpdate::Queue(_, queue) => {
                if let Some(prompt) = state.prompt.as_mut().filter(|prompt| prompt.stage != Stage::Running) {
                    let waits = queue.contains(&prompt.text);
                    prompt.stage = if waits { Stage::Queued } else { Stage::Sent };
                }
            }
            UiUpdate::Mode(_, mode) => {
                if std::mem::replace(&mut state.choice.mode, mode) != mode {
                    self.tell_choice(&state);
                }
            }
            UiUpdate::Models(models) => self.models(&mut state, models),
            UiUpdate::Skills(_, commands) => {
                if state.commands != commands {
                    state.commands = commands;
                    self.tell_commands(&state);
                }
            }
            UiUpdate::Notice(_, line) => note(&line),
            UiUpdate::CloseTab(_) => {
                let why = state.trouble.take().unwrap_or_else(|| "it cannot be opened".to_owned());
                if let Opening::Asked { request, .. } = std::mem::replace(&mut state.opening, Opening::Failed) {
                    self.editor.answer(&request, Err(Refusal::no_session(&self.id, why)));
                }
            }
            UiUpdate::GiveBack(..) => state.ends(End::Stopped),
            UiUpdate::NoKey { message, .. } => state.ends(End::Refused(needs_setup(&message))),
            // The last word on every piece of work.
            UiUpdate::Branch(..) => self.rest(&mut state),
            UiUpdate::Replay { events, standing, .. } => self.replay(&mut state, events, standing),
            UiUpdate::Toast { text, sub, error } => {
                if error {
                    note(
                        &[Some(text), sub.clone()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(": "),
                    );
                    state.trouble = sub;
                }
            }
            UiUpdate::Left(_)
            | UiUpdate::Changes(..)
            | UiUpdate::ProjectFiles(..)
            | UiUpdate::Commits(..)
            | UiUpdate::Spend(..)
            | UiUpdate::Forked(_)
            | UiUpdate::RewindPoints(..)
            | UiUpdate::Sessions(_)
            | UiUpdate::Doing(_)
            | UiUpdate::Settings(_)
            | UiUpdate::NoModelList(_)
            | UiUpdate::Usable(_)
            | UiUpdate::KeyChecked(..)
            | UiUpdate::KeySaved { .. }
            | UiUpdate::Mcp(..)
            | UiUpdate::Hooks(..)
            | UiUpdate::SkillsOf(..)
            | UiUpdate::Crew(..)
            | UiUpdate::Looks(..)
            | UiUpdate::Widgets(..) => {}
        }
    }

    fn models(&self, state: &mut State, models: ModelList) {
        let before = state.choice.options();
        state.choice.models = models;
        if state.choice.options() != before {
            self.tell_choice(state);
        }
    }

    fn tell_choice(&self, state: &State) {
        if state.opening != Opening::Done {
            return;
        }
        let choice = state.choice_now();
        let mode = &choice["modes"]["currentModeId"];
        self.update(&json!({ "sessionUpdate": "current_mode_update", "currentModeId": mode }));
        self.update(&json!({ "sessionUpdate": "config_option_update", "configOptions": choice["configOptions"] }));
    }

    fn tell_commands(&self, state: &State) {
        if state.opening != Opening::Done {
            return;
        }
        let command = |(name, what): &(String, String)| {
            let name = name.trim_start_matches('/');
            json!({ "name": name, "description": what, "input": { "hint": "what it should do" } })
        };
        let commands: Vec<Value> = state.commands.iter().map(command).collect();
        self.update(&json!({ "sessionUpdate": "available_commands_update", "availableCommands": commands }));
    }

    fn event(&self, state: &mut State, event: &Event) {
        match event {
            Event::MessageUser { .. } => {
                if let Some(prompt) = state.prompt.as_mut().filter(|prompt| prompt.stage == Stage::Sent) {
                    prompt.stage = Stage::Running;
                    prompt.end = End::Done;
                    // The editor has the message on its screen already.
                    return;
                }
            }
            Event::MessageDone { truncated, .. } => {
                let end = if *truncated { End::TooLong } else { End::Done };
                state.ends_running(end);
            }
            Event::TurnStopped { .. } => state.ends_running(End::Stopped),
            Event::SessionError { message, cause, .. } => state.ends_running(End::Refused(match cause {
                ErrorCause::Key => needs_setup(message),
                ErrorCause::Plan | ErrorCause::NoAnswer | ErrorCause::Other => Refusal::failed(message),
            })),
            Event::ModelSwitched { model, .. } => {
                if state.choice.model != *model {
                    state.choice.model = model.clone();
                    self.tell_choice(state);
                }
            }
            Event::PlanChanged {
                plan_id,
                plan,
                state: now,
                ..
            } => self.plan(state, plan_id, &plan.to_string(), now),
            Event::SessionStarted { .. }
            | Event::ThinkingDelta { .. }
            | Event::MessageDelta { .. }
            | Event::ReplyKept { .. }
            | Event::Status { .. }
            | Event::ToolCall { .. }
            | Event::ToolResultEvent { .. }
            | Event::CodeErrors { .. }
            | Event::SessionRetrying { .. }
            | Event::SessionRewound { .. }
            | Event::SessionCompacted { .. }
            | Event::ModelSteppedIn { .. }
            | Event::FilesChanged { .. } => {}
        }
        self.show(state, event);
    }

    /// Shows an event, now or from a saved conversation.
    fn show(&self, state: &mut State, event: &Event) {
        let mut shows_change_of = false;
        if let Event::ToolCall {
            call_id, name, input, ..
        } = event
        {
            let call = (name.clone(), subject(name, input));
            state.calls.insert(call_id.clone(), call);
        } else if let Event::ToolResultEvent { call_id, result, .. } = event {
            let call = state.calls.remove(call_id);
            let failed = matches!(result, ToolResult::Error { .. });
            shows_change_of = !failed && call.is_some_and(|(name, _)| shows_change(&name));
        }
        for mut update in updates(event, &self.cwd) {
            if shows_change_of && let Some(update) = update.as_object_mut() {
                update.remove("content");
            }
            self.update(&update);
        }
    }

    fn plan(&self, state: &mut State, id: &str, text: &str, now: &PlanState) {
        match now {
            PlanState::Open => {
                self.update(&chunk("agent_message_chunk", &format!("\n\n{text}\n")));
                state.plan = Some((id.to_owned(), text.to_owned()));
            }
            PlanState::PutAway | PlanState::Accepted { .. } => {
                state.plan = None;
                // Decided in another window.
                if let Some((question, _)) = state.asks_plan.take_if(|(_, asked)| asked == id) {
                    self.editor.take_back(question);
                    self.end_prompt(state, End::Done);
                }
            }
        }
    }

    fn ask(&self, state: &mut State, ask: &PendingApproval) {
        let question = &ask.question;
        // The question does not say which call it is about, only what that works on.
        let about = |(_, (_, what)): &(&String, &(String, String))| *what == question.target;
        let call = state
            .calls
            .iter()
            .find(about)
            .or_else(|| state.calls.iter().next_back());
        let id = call.map_or_else(|| format!("question-{}", ask.number), |(id, _)| id.clone());
        let mut about = json!({ "toolCallId": id });
        if !call.is_some_and(|(_, (name, _))| shows_change(name)) {
            let what = [&question.target].into_iter().chain(&question.detail).cloned();
            let what = what.collect::<Vec<_>>().join("\n");
            about["content"] = json!([content(&format!("{}\n{}", question.verb, fenced(&what)))]);
        }
        let mut options = vec![json!({ "optionId": "once", "name": "Allow once", "kind": "allow_once" })];
        if !question.untrusted {
            let always = "Allow this until the turn ends";
            options.push(json!({ "optionId": "always", "name": always, "kind": "allow_always" }));
        }
        options.push(json!({ "optionId": "no", "name": "Deny", "kind": "reject_once" }));
        let matter = Matter::Call(ask.number);
        state.asks = Some(self.editor.ask(&self.id, matter, &about, &json!(options)));
    }

    /// A piece of work is over: the turn of the prompt, or something before it.
    fn rest(&self, state: &mut State) {
        let runs = |prompt: &Prompt| prompt.stage == Stage::Running;
        if state.asks_plan.is_some() || !state.prompt.as_ref().is_some_and(runs) {
            return;
        }
        let is_done = |prompt: &Prompt| matches!(prompt.end, End::Done) && !prompt.is_cancelled;
        match state.plan.take().filter(|_| state.prompt.as_ref().is_some_and(is_done)) {
            Some((plan, text)) => {
                let options = json!([
                    { "optionId": "build", "name": "Build the plan", "kind": "allow_once" },
                    { "optionId": "auto", "name": "Build the plan in Auto, without questions", "kind": "allow_once" },
                    { "optionId": "no", "name": "Not yet", "kind": "reject_once" },
                ]);
                let call = json!({ "toolCallId": plan, "title": "Plan", "content": [content(&text)] });
                let question = self.editor.ask(&self.id, Matter::Plan(plan.clone()), &call, &options);
                state.asks_plan = Some((question, plan));
            }
            None => {
                let end = state
                    .prompt
                    .as_mut()
                    .map(|prompt| std::mem::replace(&mut prompt.end, End::Done));
                self.end_prompt(state, end.unwrap_or(End::Done));
            }
        }
    }

    /// The whole session, because it was opened, or because its server is a new one.
    fn replay(&self, state: &mut State, events: Vec<Event>, standing: Standing) {
        state.choice.mode = standing.mode;
        let (request, shows) = match std::mem::replace(&mut state.opening, Opening::Done) {
            Opening::Asked { request, shows } => (request, shows),
            Opening::Failed | Opening::Done => {
                let runs = |prompt: &Prompt| prompt.stage == Stage::Running;
                if standing.turn_ms.is_none() && state.prompt.as_ref().is_some_and(runs) {
                    let why = "the background server ended in the middle of this turn; send the message again";
                    self.end_prompt(state, End::Refused(Refusal::failed(why)));
                }
                return;
            }
        };
        for event in still_counting(events) {
            if let Event::SessionStarted { model, .. } | Event::ModelSwitched { model, .. } = &event {
                state.choice.model = model.clone();
            }
            if shows {
                self.show(state, &event);
            }
        }
        self.editor.answer(&request, Ok(state.choice_now()));
        self.tell_commands(state);
        if let Some(ask) = standing.ask {
            self.ask(state, &ask);
        }
    }
}

fn needs_setup(message: &str) -> Refusal {
    Refusal::needs_setup(format!("{message}. Run `ez setup` in a terminal"))
}

/// Says something the protocol has no place for, where editors keep their logs.
fn note(line: &str) {
    output::error_line(&format!("ez acp: {}", ez_core::visible_text(line)));
}

/// The events without the turns the user went back from.
fn still_counting(events: Vec<Event>) -> Vec<Event> {
    let mut kept: Vec<Event> = Vec::with_capacity(events.len());
    for event in events {
        if let Event::SessionRewound { message_id, .. } = &event {
            let first = |event: &Event| matches!(event, Event::MessageUser { message_id: id, .. } if id == message_id);
            if let Some(at) = kept.iter().position(first) {
                kept.truncate(at);
            }
        } else {
            kept.push(event);
        }
    }
    kept
}
