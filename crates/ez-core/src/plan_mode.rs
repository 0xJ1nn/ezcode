//! Plan mode: the model is told what it may do, writes a plan, and the user builds it or puts it away.

use ez_models::{AnyProvider, Message, ToolCall};
use ez_protocol::{Event, PermissionMode, Plan, PlanState, ToolResult};
use tokio_util::sync::CancellationToken;

use crate::gate::ApprovalGate;
use crate::session::Session;
use crate::turn::{ToolExecutor, TurnEnd};

/// The tool the model writes its plan with.
pub(crate) const PLAN: &str = "plan";

/// Why a call that would change something does not run in Plan mode.
pub(crate) const CHANGES_NOTHING: &str =
    "Plan mode changes nothing and runs no commands. Read, search and ask, then call plan with what you would do.";

/// Why a plan is refused in every other mode.
pub(crate) const NOT_PLANNING: &str = "Plan mode is off, so nobody waits for a plan: do the work, or ask.";

const ENTERED: &str = "\n\nFrom ez: Plan mode is on, so change nothing. Read and search, and ask the user what only they \
can decide. Then call plan once, with the whole plan: what is wrong or wanted, the steps in order with the file each \
one changes, and how the result is checked. The user reads it before anything is done. When they want it changed, \
call plan again with all of it. A question that needs no change is only answered.";

const LEFT: &str = "\n\nFrom ez: Plan mode is off, and files and commands may be changed and run again. Do a plan from \
before only when the user asks for it.";

/// The plans of a session, and whether the model works in Plan mode as far as it knows.
#[derive(Debug, Default)]
pub(crate) struct Plans {
    all: Vec<Written>,
    /// The mode the conversation tells the model of. Only the running session has these words, not its log.
    told: bool,
    /// Whether the user changed the open plan and the model has not heard of it.
    edited: bool,
    /// The plan this step wrote, as text. It ends the turn.
    pub(crate) written: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Written {
    id: String,
    plan: Plan,
    state: PlanState,
    /// Whether the user changed the plan since the model wrote it.
    edited: bool,
}

impl Plans {
    /// The plans a session's events describe.
    pub(crate) fn from_events(events: &[Event]) -> Self {
        let all = written(events);
        let edited = all
            .last()
            .is_some_and(|last| last.edited && last.state == PlanState::Open);
        Self {
            all,
            edited,
            ..Self::default()
        }
    }
}

fn written(events: &[Event]) -> Vec<Written> {
    let mut all: Vec<Written> = Vec::new();
    for (at, event) in events.iter().enumerate() {
        if let Event::PlanChanged {
            plan_id, plan, state, ..
        } = event
        {
            let was = all.iter().find(|known| known.id == *plan_id);
            let edited = was.is_some_and(|known| known.edited || (known.plan != *plan && *state == PlanState::Open));
            all.retain(|known| known.id != *plan_id);
            all.push(Written {
                id: plan_id.clone(),
                plan: plan.clone(),
                state: state.clone(),
                edited,
            });
        }
        if let Event::SessionRewound { message_id: first, .. } = event {
            let starts = |event: &Event| matches!(event, Event::MessageUser { message_id, .. } if message_id == first);
            all = written(&events[..events[..at].iter().position(starts).unwrap_or(at)]);
            for known in &mut all {
                // The message that began the work is gone, and the plan waits again.
                if matches!(&known.state, PlanState::Accepted { message_id, .. } if message_id == first) {
                    known.state = PlanState::Open;
                }
            }
        }
    }
    all
}

/// Adds to the end of what the model reads next without mutating already-sent prefix messages.
fn add_to_last(messages: &mut [Message], note: &str) -> bool {
    for message in messages.iter_mut().rev() {
        match message {
            Message::User { text }
            | Message::Tool {
                result: ToolResult::Pictures { text, .. } | ToolResult::Error { message: text },
                ..
            } => text.push_str(note),
            Message::Tool {
                result: ToolResult::Ok { output },
                ..
            } => {
                let text = output.as_str().map_or_else(|| output.to_string(), str::to_owned);
                *output = format!("{text}{note}").into();
            }
            Message::Image(_) => continue,
            Message::Model { .. } | Message::System { .. } => return false,
        }
        return true;
    }
    false
}

/// A message as it was written, without what the model was told about the mode.
pub(crate) fn without_note(text: &str) -> String {
    text.replace(ENTERED, "").replace(LEFT, "")
}

impl Session {
    /// Tells the model when Plan mode began or ended since it last heard of it, and what the user changed in its plan.
    pub(crate) fn tell_mode(&mut self) {
        let planning = self.controls.rules().mode == PermissionMode::Plan;
        if planning != self.plans.told && add_to_last(&mut self.messages, if planning { ENTERED } else { LEFT }) {
            self.plans.told = planning;
        }
        self.tell_edit();
    }

    /// Tells the model what the open plan says since the user changed it.
    fn tell_edit(&mut self) {
        if !self.plans.edited {
            return;
        }
        if let Some(open) = self.find_plan(|known| known.state == PlanState::Open) {
            self.plans.edited = false;
            let note = format!("\n\nFrom ez: the user changed the plan. It says now:\n\n{}", open.plan);
            add_to_last(&mut self.messages, &note);
        }
    }

    /// Tells the model again what a summary left out.
    pub(crate) fn repeat_mode(&mut self) {
        if self.plans.told {
            add_to_last(&mut self.messages, ENTERED);
        }
    }

    /// Shows the user the plan a call wrote, in the place of the one before it.
    pub(crate) fn write_plan(&mut self, call: ToolCall) {
        if let Ok(plan) = serde_json::from_value::<Plan>(call.input) {
            self.put_open_plan_away();
            self.plans.edited = false;
            self.plans.written = Some(plan.to_string());
            self.change_plan(call.call_id, plan, PlanState::Open);
        }
    }

    /// Says what became of a plan.
    fn change_plan(&mut self, plan_id: String, plan: Plan, state: PlanState) {
        self.plans.all.retain(|known| known.id != plan_id);
        self.plans.all.push(Written {
            id: plan_id.clone(),
            plan: plan.clone(),
            state: state.clone(),
            edited: self.plans.edited,
        });
        self.emit(Event::PlanChanged {
            session_id: self.id.clone(),
            plan_id,
            plan,
            state,
        });
    }

    fn find_plan(&self, fits: impl Fn(&Written) -> bool) -> Option<Written> {
        self.plans.all.iter().rfind(|known| fits(known)).cloned()
    }

    fn put_open_plan_away(&mut self) {
        if let Some(open) = self.find_plan(|known| known.state == PlanState::Open) {
            self.change_plan(open.id, open.plan, PlanState::PutAway);
        }
    }

    /// Puts an open plan out of the way before a message that asks for something else.
    pub(crate) fn leave_plan(&mut self) {
        if self.controls.rules().mode != PermissionMode::Plan {
            self.put_open_plan_away();
        }
    }

    /// Changes what an open plan says. One without a step or with an empty text is not taken, as from the model.
    pub fn edit_plan(&mut self, id: &str, plan: Plan) {
        let known = self.find_plan(|known| known.id == id && known.state == PlanState::Open);
        if known.is_some_and(|known| known.plan != plan) && plan.is_whole() {
            self.plans.edited = true;
            self.change_plan(id.to_owned(), plan, PlanState::Open);
        }
    }

    /// Puts the plan with this id away, when it is open. Nothing of it is done.
    pub fn put_plan_away(&mut self, id: &str) {
        if let Some(found) = self.find_plan(|known| known.id == id && known.state == PlanState::Open) {
            self.change_plan(found.id, found.plan, PlanState::PutAway);
        }
    }

    /// Opens a plan again that was put away.
    pub fn show_plan(&mut self, id: &str) {
        if let Some(found) = self.find_plan(|known| known.id == id && known.state == PlanState::PutAway) {
            self.put_open_plan_away();
            self.change_plan(found.id, found.plan, PlanState::Open);
        }
    }

    /// Has the model do an open plan, in the mode the session is in now. `None` when there is no such plan, or
    /// when the session is still in Plan mode.
    pub async fn build_plan<P, T, G>(
        &mut self,
        id: &str,
        provider: &P,
        tools: &T,
        gate: &G,
        cancel: CancellationToken,
    ) -> Option<TurnEnd>
    where
        P: AnyProvider,
        T: ToolExecutor,
        G: ApprovalGate,
    {
        let mode = self.controls.rules().mode;
        let open = self.find_plan(|known| known.id == id && known.state == PlanState::Open)?;
        if mode == PermissionMode::Plan {
            return None;
        }
        let text = format!(
            "Build the plan.\n\n{}\n\nIts steps are the todo list already; keep it current.",
            open.plan
        );
        // Said before the message, so a window knows whose words it is.
        let message_id = format!("m-{}", self.last_message + 1);
        self.change_plan(open.id, open.plan, PlanState::Accepted { mode, message_id });
        self.begin_turn(&text, Vec::new()).await;
        Some(self.continue_turn(provider, tools, gate, cancel).await)
    }

    /// Takes the plans back to where the conversation went, and says which ones changed by it.
    pub(crate) fn rewind_plans(&mut self) {
        let before = std::mem::replace(&mut self.plans, Plans::from_events(&self.record));
        for now in self.plans.all.clone() {
            let changed = before
                .all
                .iter()
                .find(|known| known.id == now.id)
                .is_some_and(|known| known.state != now.state || known.plan != now.plan);
            if changed {
                self.change_plan(now.id, now.plan, now.state);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Plans, written};
    use ez_protocol::{Event, Plan, PlanState, PlanStep};

    fn plan(say: &str) -> Plan {
        Plan {
            say: say.to_owned(),
            steps: vec![PlanStep {
                text: "One source of time".to_owned(),
                file: None,
            }],
            check: "cargo test".to_owned(),
        }
    }

    fn user(message_id: &str) -> Event {
        Event::MessageUser {
            session_id: "s-1".to_owned(),
            message_id: message_id.to_owned(),
            text: "go".to_owned(),
            images: Vec::new(),
        }
    }

    fn changed(plan: Plan) -> Event {
        Event::PlanChanged {
            session_id: "s-1".to_owned(),
            plan_id: "c-1".to_owned(),
            plan,
            state: PlanState::Open,
        }
    }

    fn rewound(message_id: &str) -> Event {
        Event::SessionRewound {
            session_id: "s-1".to_owned(),
            turn: 1,
            message_id: message_id.to_owned(),
            restored: Vec::new(),
            kept: Vec::new(),
        }
    }

    #[test]
    fn an_edit_thrown_away_by_a_rewind_is_not_told_again() {
        let first = plan("Why.");
        let second = plan("Why, changed.");
        let events = [
            user("m-1"),
            changed(first.clone()),
            user("m-2"),
            changed(second),
            rewound("m-2"),
        ];
        let plans = Plans::from_events(&events);
        assert!(!plans.edited);
        assert_eq!(written(&events).last().map(|known| &known.plan), Some(&first));
    }

    #[test]
    fn an_edit_kept_in_the_log_is_told_once() {
        let first = plan("Why.");
        let second = plan("Why, changed.");
        let plans = Plans::from_events(&[user("m-1"), changed(first), changed(second.clone())]);
        assert!(plans.edited);
        assert_eq!(written(&[changed(second)]).len(), 1);
    }
}
