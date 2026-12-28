//! Plans: what became of each one, the to-do list an accepted one turns into, and what the user does with them.

use ez_protocol::{PermissionMode, Plan, PlanState, SessionAction};

use crate::store::{AppState, SessionView, TodoItem, TodoStatus, TranscriptItem};

impl SessionView {
    /// Shows what became of a plan. One that opens again comes back to the end of the conversation.
    pub(super) fn change_plan(&mut self, id: String, plan: Plan, state: PlanState, at: &str) {
        if let PlanState::Accepted { mode, message_id } = &state {
            self.taken = Some((message_id.clone(), *mode, plan.clone()));
        }
        let item = TranscriptItem::Plan {
            id: id.clone(),
            at: at.to_owned(),
            plan,
            state,
        };
        let same = |known: &TranscriptItem| matches!(known, TranscriptItem::Plan { id: known, .. } if *known == id);
        let known = self.transcript.iter().rposition(same);
        let opens = matches!(
            &item,
            TranscriptItem::Plan {
                state: PlanState::Open,
                ..
            }
        );
        match known {
            Some(index) if !opens => self.transcript[index] = item,
            Some(index) => {
                self.transcript.remove(index);
                self.context_from -= usize::from(index < self.context_from);
                self.drawn.clear();
                self.transcript.push(item);
            }
            None => self.transcript.push(item),
        }
    }

    /// Adds a message to the conversation. The one that has a plan built shows the mode and the steps instead.
    pub(super) fn show_message(&mut self, id: String, at: &str, text: String, steer: bool) {
        let at = at.to_owned();
        let Some((_, mode, plan)) = self.taken.take_if(|(message, ..)| *message == id) else {
            self.transcript.push(TranscriptItem::User { id, at, text, steer });
            return;
        };
        let item = |(index, step): (usize, ez_protocol::PlanStep)| TodoItem {
            text: step.text,
            status: if index == 0 {
                TodoStatus::InProgress
            } else {
                TodoStatus::Pending
            },
        };
        let steps: Vec<TodoItem> = plan.steps.into_iter().enumerate().map(item).collect();
        self.transcript.push(TranscriptItem::Building {
            id: id.clone(),
            at: at.clone(),
            text,
            mode,
        });
        self.transcript.push(TranscriptItem::Todo {
            at,
            steps: steps.clone(),
        });
        self.set_todo(id, steps);
    }

    /// Takes a list of steps the model works through, set by a call or by the message of a plan.
    pub(super) fn set_todo(&mut self, set_by: String, steps: Vec<TodoItem>) {
        self.todo_lists.push((set_by, steps.clone()));
        self.todo = steps;
        self.follow_todo();
    }

    /// Keeps the list under an accepted plan as it is now, until the user asks for something else.
    pub(super) fn follow_todo(&mut self) {
        for item in self.transcript.iter_mut().rev() {
            match item {
                TranscriptItem::Todo { steps, .. } => {
                    steps.clone_from(&self.todo);
                    return;
                }
                TranscriptItem::User { steer: false, .. } => return,
                TranscriptItem::User { .. }
                | TranscriptItem::Building { .. }
                | TranscriptItem::Plan { .. }
                | TranscriptItem::Thinking { .. }
                | TranscriptItem::Reply { .. }
                | TranscriptItem::Tool { .. }
                | TranscriptItem::Notice { .. }
                | TranscriptItem::Error { .. }
                | TranscriptItem::TurnEnd { .. } => {}
            }
        }
    }

    fn last_plan(&self) -> Option<(&String, &Plan, &PlanState)> {
        self.transcript.iter().rev().find_map(|item| {
            let TranscriptItem::Plan { id, plan, state, .. } = item else {
                return None;
            };
            Some((id, plan, state))
        })
    }

    /// The plan that waits for the user.
    pub(crate) fn open_plan(&self) -> Option<(&String, &Plan)> {
        let (id, plan, state) = self.last_plan()?;
        (*state == PlanState::Open).then_some((id, plan))
    }
}

impl AppState {
    /// Has the open plan built in a mode, which the session is in from then on.
    pub(crate) fn build_plan(&mut self, mode: PermissionMode) {
        let Some((id, _)) = self.view.open_plan() else {
            return;
        };
        let id = id.clone();
        if self.view.is_busy() {
            let hint = Some("wait for it, or stop it with esc".to_owned());
            self.toast = Some(("still working".to_owned(), hint, true));
            return;
        }
        self.set_mode(mode);
        self.view.scroll = 0;
        self.tell(SessionAction::BuildPlan(id));
    }

    /// Puts the open plan in the prompt as text. What is being written there is not thrown away.
    pub(crate) fn edit_plan(&mut self) {
        let Some(text) = self.view.open_plan().map(|(_, plan)| plan.to_string()) else {
            return;
        };
        if !self.view.input.is_empty() {
            let hint = Some("send or clear what you are writing first".to_owned());
            self.toast = Some(("the prompt is in use".to_owned(), hint, true));
            return;
        }
        self.insert_input(&text);
    }

    /// Puts the open plan away, and says whether there was one.
    pub(crate) fn put_plan_away(&mut self) -> bool {
        let id = self.view.open_plan().map(|(id, _)| id.clone());
        let found = id.is_some();
        if let Some(id) = id {
            self.tell(SessionAction::PutPlanAway(id));
        }
        found
    }

    /// Works in Plan mode, with the last plan back when it was put away.
    pub(crate) fn plan_again(&mut self) {
        self.set_mode(PermissionMode::Plan);
        if let Some((id, _, PlanState::PutAway)) = self.view.last_plan() {
            let id = id.clone();
            self.view.scroll = 0;
            self.tell(SessionAction::ShowPlan(id));
        }
    }
}
