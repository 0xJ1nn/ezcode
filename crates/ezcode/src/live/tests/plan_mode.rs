//! A plan from the server: built, changed, put away and shown again.

use ez_client::reading::TodoStatus;
use ez_protocol::{Event, MemberState, PermissionMode, Plan, PlanState, PlanStep, SessionAction, UiAction, UiUpdate};
use rune::{Key, KeyEvent};
use serde_json::json;

use super::{Test, doing, opened};
use crate::session::{Part, Planned};

fn step(text: &str, file: Option<&str>) -> PlanStep {
    PlanStep {
        text: text.to_owned(),
        file: file.map(str::to_owned),
    }
}

fn plan(steps: Vec<PlanStep>) -> Plan {
    Plan {
        say: "Retries are not safe.".to_owned(),
        steps,
        check: "cargo test".to_owned(),
    }
}

fn two() -> Plan {
    plan(vec![step("Store the id", Some("src/hooks.rs")), step("Test it", None)])
}

fn became(state: PlanState) -> UiUpdate {
    UiUpdate::Event(Event::PlanChanged {
        session_id: "a".to_owned(),
        plan_id: "c-1".to_owned(),
        plan: two(),
        state,
    })
}

fn said(id: &str) -> UiUpdate {
    UiUpdate::Event(Event::MessageUser {
        session_id: "a".to_owned(),
        message_id: id.to_owned(),
        text: "Go on".to_owned(),
        images: Vec::new(),
    })
}

fn call(id: &str, name: &str, input: serde_json::Value) -> UiUpdate {
    UiUpdate::Event(Event::ToolCall {
        session_id: "a".to_owned(),
        call_id: id.to_owned(),
        name: name.to_owned(),
        input,
    })
}

fn accepted() -> PlanState {
    PlanState::Accepted {
        mode: PermissionMode::Build,
        message_id: "m-2".to_owned(),
    }
}

/// A session whose plan waits for the user.
fn waiting() -> Test {
    let mut test = opened();
    test.window.click("session-a");
    test.says([said("m-1"), call("c-1", "plan", json!({})), became(PlanState::Open)]);
    test.asked();
    test
}

fn escape(test: &mut Test) {
    test.window.key(KeyEvent::from(Key::Escape));
    test.frames();
}

fn told(actions: impl IntoIterator<Item = SessionAction>) -> Vec<UiAction> {
    let to = |action| UiAction::Session("a".to_owned(), action);
    actions.into_iter().map(to).collect()
}

fn plans(test: &Test) -> Vec<&Planned> {
    let talk = test.window.state.tale.talk.iter();
    talk.filter_map(|part| match part {
        Part::Plan(plan) => Some(plan),
        _ => None,
    })
    .collect()
}

#[test]
fn a_plan_stands_in_place_of_the_call_that_wrote_it() {
    let test = waiting();
    let talk = &test.window.state.tale.talk;
    assert!(matches!(talk.as_slice(), [Part::You { .. }, Part::Plan(_)]), "{talk:?}");
    assert_eq!(test.window.state.hint(), "Write what to change in the plan\u{2026}");
}

#[test]
fn a_plan_is_built_in_the_mode_of_the_button() {
    for (button, mode) in [("build", PermissionMode::Build), ("build-auto", PermissionMode::Auto)] {
        let mut test = waiting();
        test.window.click(button);
        test.frames();
        let id = "c-1".to_owned();
        assert_eq!(
            test.asked(),
            told([SessionAction::SetMode(mode), SessionAction::BuildPlan(id)])
        );
        assert_eq!(test.window.state.choices.mode, mode);
    }
}

#[test]
fn a_plan_is_not_built_while_something_else_runs() {
    let mut test = waiting();
    test.says([UiUpdate::Doing(vec![doing("a", false, true)])]);
    test.window.click("build");
    assert!(test.asked().is_empty());
    assert!(test.window.state.toast.is_some());
}

#[test]
fn escape_puts_a_plan_away_and_it_can_be_shown_again() {
    let mut test = waiting();
    escape(&mut test);
    let id = "c-1".to_owned();
    assert_eq!(test.asked(), told([SessionAction::PutPlanAway(id.clone())]));
    test.says([became(PlanState::PutAway)]);
    escape(&mut test);
    assert!(test.asked().is_empty(), "there is nothing left to put away");
    test.window.click("show-plan");
    assert_eq!(test.asked(), told([SessionAction::ShowPlan(id)]));
}

#[test]
fn a_plan_that_opens_again_stands_at_the_end() {
    let mut test = waiting();
    test.says([became(PlanState::PutAway), said("m-3"), became(PlanState::Open)]);
    let talk = &test.window.state.tale.talk;
    assert!(
        matches!(talk.as_slice(), [Part::You { .. }, Part::You { .. }, Part::Plan(_)]),
        "{talk:?}"
    );
}

#[test]
fn the_steps_of_a_plan_can_be_changed() {
    let mut test = waiting();
    test.window.click("edit-plan");
    test.frames();
    test.window.click("remove-0");
    test.frames();
    test.window.click("step-new");
    for letter in "Write it down".chars() {
        test.window.key(KeyEvent::from(Key::Text(letter.to_string())));
        test.window.frame(1.0 / 60.0);
    }
    test.window.key(KeyEvent::from(Key::Enter));
    test.frames();
    test.window.click("save-plan");
    let changed = plan(vec![step("Test it", None), step("Write it down", None)]);
    assert_eq!(test.asked(), told([SessionAction::EditPlan("c-1".to_owned(), changed)]));
}

#[test]
fn a_plan_that_was_not_changed_is_not_saved_and_escape_leaves_the_changes() {
    let mut test = waiting();
    test.window.click("edit-plan");
    test.frames();
    test.window.click("save-plan");
    test.frames();
    test.window.click("edit-plan");
    test.frames();
    test.window.click("step-1");
    escape(&mut test);
    assert!(test.window.state.tale.edit.is_none());
    assert!(test.asked().is_empty(), "the plan still waits");
}

#[test]
fn an_accepted_plan_shows_how_far_it_is() {
    let mut test = waiting();
    test.says([became(accepted()), said("m-2")]);
    let talk = &test.window.state.tale.talk;
    let mode = PermissionMode::Build;
    assert!(
        matches!(talk.last(), Some(Part::Building { mode: built, .. }) if *built == mode),
        "{talk:?}"
    );
    let done = |test: &Test| {
        plans(test)
            .first()
            .map(|plan| plan.todo.iter().map(|item| item.status).collect::<Vec<_>>())
    };
    assert_eq!(done(&test), Some(vec![TodoStatus::InProgress, TodoStatus::Pending]));
    assert_eq!(test.window.state.tale.facts.todo.len(), 2);

    let items = |second: &str| json!({"items": [{"text": "Store the id", "status": "done"}, {"text": "Test it", "status": second}]});
    test.says([said("m-3"), call("c-2", "todo", items("in_progress"))]);
    let halfway = Some(vec![TodoStatus::Done, TodoStatus::InProgress]);
    assert_eq!(done(&test), halfway, "a word in between does not end the work");

    let idle = Event::Status {
        session_id: "a".to_owned(),
        member: "ez".to_owned(),
        state: MemberState::Idle,
    };
    test.says([UiUpdate::Event(idle), said("m-4"), call("c-3", "todo", items("done"))]);
    assert_eq!(done(&test), halfway, "the next message is about something else");
}

#[test]
fn going_back_to_before_the_work_opens_the_plan_again() {
    let mut test = waiting();
    test.says([became(accepted()), said("m-2")]);
    let back = Event::SessionRewound {
        session_id: "a".to_owned(),
        turn: 1,
        message_id: "m-2".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    };
    test.says([UiUpdate::Event(back), became(PlanState::Open)]);
    assert!(test.window.state.tale.open_plan().is_some());
    assert_eq!(plans(&test).len(), 1);
    let builds = |part: &Part| matches!(part, Part::Building { .. });
    assert!(!test.window.state.tale.talk.iter().any(builds));
}
