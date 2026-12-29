//! Plans: what became of each one, and what the user changes in the one that is open.

use ez_client::reading::{TodoItem, TodoStatus};
use ez_protocol::{Plan, PlanState, PlanStep};
use rune::TextEdit;

use super::Tale;
use crate::session::{Part, Planned};

/// The open plan while its steps are changed.
#[derive(Debug, Clone)]
pub struct Edit {
    /// The id of the plan.
    pub id: String,
    /// The text of each step, and the file it changes.
    pub steps: Vec<(TextEdit, Option<String>)>,
    /// A step that is not added yet.
    pub new: TextEdit,
}

impl Edit {
    /// Adds the step that was written, if one was.
    pub fn add(&mut self) {
        let new = std::mem::take(&mut self.new);
        if !new.text.trim().is_empty() {
            self.steps.push((new, None));
        }
    }

    /// The steps that say something.
    pub fn steps(&self) -> Vec<PlanStep> {
        let new = (self.new.clone(), None);
        let all = self.steps.iter().chain([&new]);
        let step = |(text, file): &(TextEdit, Option<String>)| PlanStep {
            text: text.text.trim().to_owned(),
            file: file.clone(),
        };
        all.map(step).filter(|step| !step.text.is_empty()).collect()
    }
}

/// The steps of a plan as things to do, the first of which is being done.
pub fn to_do(plan: &Plan) -> Vec<TodoItem> {
    let item = |(place, step): (usize, &PlanStep)| TodoItem {
        text: step.text.clone(),
        status: if place == 0 {
            TodoStatus::InProgress
        } else {
            TodoStatus::Pending
        },
    };
    plan.steps.iter().enumerate().map(item).collect()
}

impl Part {
    /// The plan with this id, when it is this part.
    fn plan(&mut self, id: &str) -> Option<&mut Planned> {
        match self {
            Self::Plan(plan) if plan.id == id => Some(plan),
            _ => None,
        }
    }
}

impl Tale {
    /// Shows what became of a plan. One that opens again comes back to the end of the conversation.
    pub(super) fn change_plan(&mut self, id: String, plan: Plan, state: PlanState) {
        self.drop_step(&id);
        let known = self
            .talk
            .iter()
            .position(|part| matches!(part, Part::Plan(known) if known.id == id));
        if self.edit.as_ref().is_some_and(|edit| edit.id == id) {
            self.edit = None;
        }
        if let PlanState::Accepted { mode, .. } = &state {
            self.mode = Some(*mode);
        }
        let opens = state == PlanState::Open;
        let todo = to_do(&plan);
        let now = Part::Plan(Planned {
            id,
            plan,
            state,
            todo,
            whole: false,
        });
        match known {
            Some(at) if !opens => self.talk[at] = now,
            Some(at) => {
                self.talk.remove(at);
                self.put(now);
            }
            None => self.put(now),
        }
    }

    /// The card of a plan stands for the call that wrote it.
    fn drop_step(&mut self, call: &str) {
        self.talk.retain_mut(|part| {
            let Part::Steps { steps, .. } = part else { return true };
            let before = steps.len();
            steps.retain(|step| step.call != call);
            !steps.is_empty() || before == 0
        });
    }

    /// Keeps the steps of an accepted plan as they are now, until the user asks for something else.
    pub(super) fn follow_plan(&mut self) {
        if let Some(id) = &self.builds
            && let Some(plan) = self.talk.iter_mut().find_map(|part| part.plan(id))
        {
            plan.todo.clone_from(&self.facts.todo);
        }
    }

    /// The part a message becomes. The one that has a plan built shows the mode instead of its words.
    pub(super) fn said(&mut self, id: String, words: String) -> Part {
        let taken = self.talk.iter().rev().find_map(|part| match part {
            Part::Plan(Planned {
                id: plan,
                state: PlanState::Accepted { mode, message_id },
                ..
            }) if *message_id == id => Some((plan.clone(), *mode)),
            _ => None,
        });
        if let Some((plan, mode)) = taken {
            self.builds = Some(plan);
            return Part::Building { mode, id };
        }
        if !self.busy {
            self.builds = None;
        }
        Part::You { words, note: None, id }
    }

    /// The plan that waits for the user.
    pub fn open_plan(&self) -> Option<&Planned> {
        self.talk.iter().rev().find_map(|part| match part {
            Part::Plan(plan) if plan.state == PlanState::Open => Some(plan),
            _ => None,
        })
    }

    /// Shows all of an accepted plan, or folds it.
    pub fn fold_plan(&mut self, id: &str) {
        if let Some(plan) = self.talk.iter_mut().find_map(|part| part.plan(id)) {
            plan.whole = !plan.whole;
        }
    }

    /// Begins to change the open plan.
    pub fn edit_plan(&mut self) {
        let edit = self.open_plan().map(|open| Edit {
            id: open.id.clone(),
            steps: open
                .plan
                .steps
                .iter()
                .map(|step| (TextEdit::new(step.text.clone()), step.file.clone()))
                .collect(),
            new: TextEdit::default(),
        });
        self.edit = edit;
    }
}
