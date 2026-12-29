//! The plan of the design, and what becomes of it.

use ez_protocol::{Event, PermissionMode, Plan, PlanState, PlanStep};
use ezcode::{Tale, Window};

fn plan() -> Plan {
    let step = |(text, file): (&str, &str)| PlanStep {
        text: text.to_owned(),
        file: Some(file.to_owned()),
    };
    let steps = [
        (
            "Add a table for the ids of events",
            "migrations/0012_webhook_events.sql",
        ),
        (
            "Store each id before any work, so a repeat is skipped",
            "src/webhooks.rs",
        ),
        ("Wait one second before the first retry, then double it", "src/retry.rs"),
        (
            "Test a repeat, a wrong signature and a slow database",
            "tests/webhooks.rs",
        ),
    ];
    Plan {
        say: "Stripe sends an event again when it gets no answer in time. So each event id is stored first, and a repeat is skipped.".to_owned(),
        steps: steps.map(step).to_vec(),
        check: "`cargo test webhooks`".to_owned(),
    }
}

fn said(id: &str, text: &str) -> Event {
    Event::MessageUser {
        session_id: "s".to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    }
}

/// A plan that came to this.
fn became(window: &mut Window, state: PlanState) {
    let mut tale = Tale::default();
    tale.apply(said("m-1", "Add billing webhooks and make retries safe."), None);
    let change = |state| Event::PlanChanged {
        session_id: "s".to_owned(),
        plan_id: "c-1".to_owned(),
        plan: plan(),
        state,
    };
    tale.apply(change(state), None);
    window.choices.mode = PermissionMode::Plan;
    window.tale = tale;
}

/// It waits for the user.
pub fn open(window: &mut Window) {
    became(window, PlanState::Open);
}

/// Its steps are changed.
pub fn edit(window: &mut Window) {
    open(window);
    window.tale.edit_plan();
}

/// It was put away.
pub fn put_away(window: &mut Window) {
    became(window, PlanState::PutAway);
}

/// It is built.
pub fn accepted(window: &mut Window) {
    let mode = PermissionMode::Build;
    let message_id = "m-2".to_owned();
    became(window, PlanState::Accepted { mode, message_id });
    window.tale.apply(said("m-2", "Build the plan."), None);
    window.choices.mode = mode;
}
