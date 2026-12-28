//! Plan mode: the plan on screen, its keys, and what an accepted one turns into.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{Event, MemberState, ModelId, PermissionMode, Plan, PlanState, PlanStep, SessionAction, UiAction};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, TodoStatus, TranscriptItem};

mod frame;
mod shots;

const ID: &str = "s-1";

fn plan() -> Plan {
    let step = |text: &str, file: &str| PlanStep {
        text: text.to_owned(),
        file: Some(file.to_owned()),
    };
    Plan {
        say: "The provider sends an event again when it gets no answer in time. So each event id is stored first, \
              and a repeat returns early."
            .to_owned(),
        steps: vec![
            step("Add a table for the ids of events", "migrations/0012.sql"),
            step(
                "Store the id before any work, and return early for a repeat",
                "billing/webhooks.ts",
            ),
            step(
                "Mark an invoice paid once, inside one transaction",
                "billing/invoices.ts",
            ),
            step(
                "Test a resend, a wrong signature and a slow database",
                "tests/replay.test.ts",
            ),
        ],
        check: "npm test -- webhooks".to_owned(),
    }
}

fn say(state: &mut AppState, id: &str, text: &str) {
    state.apply_event(Event::MessageUser {
        session_id: ID.to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    });
}

fn change(state: &mut AppState, id: &str, became: PlanState) {
    state.apply_event(Event::PlanChanged {
        session_id: ID.to_owned(),
        plan_id: id.to_owned(),
        plan: plan(),
        state: became,
    });
}

fn now(state: &mut AppState, does: MemberState) {
    state.apply_event(Event::Status {
        session_id: ID.to_owned(),
        member: "builder".to_owned(),
        state: does,
    });
}

/// A session in Plan mode whose first turn ended with a plan.
fn planned() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = ID.to_owned();
    state.view.mode = PermissionMode::Plan;
    state.timestamps = false;
    say(&mut state, "m-1", "add billing webhooks");
    change(&mut state, "c-1", PlanState::Open);
    now(&mut state, MemberState::Idle);
    state
}

fn accept(state: &mut AppState, mode: PermissionMode) {
    let message_id = "m-2".to_owned();
    change(state, "c-1", PlanState::Accepted { mode, message_id });
    say(state, "m-2", "Build the plan.");
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn answer(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
    press(state, KeyCode::Enter);
}

fn click(state: &mut AppState, target: &str) {
    frame::rows(state, 120, 40);
    let spot = state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == target)
        .map(|hit| hit.rect);
    assert!(spot.is_some(), "{target} can be clicked");
    let Some(spot) = spot else { return };
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: spot.x + 1,
        row: spot.y,
        modifiers: KeyModifiers::NONE,
    };
    handle_mouse(state, event);
}

fn done(state: &mut AppState) -> Vec<SessionAction> {
    let ours = |action| match action {
        UiAction::Session(id, action) if id == ID => Some(action),
        _ => None,
    };
    state.pending_actions.drain(..).filter_map(ours).collect()
}

fn build(mode: PermissionMode) -> [SessionAction; 2] {
    [SessionAction::SetMode(mode), SessionAction::BuildPlan("c-1".to_owned())]
}

#[test]
fn a_plan_shows_its_steps_files_check_and_keys() {
    for (width, height) in [(160, 48), (120, 40), (80, 30)] {
        shots::snapshot_screen("plan_open", &mut planned(), width, height);
    }
}

#[test]
fn y_builds_in_build_and_a_in_auto() {
    for (key, mode) in [("y", PermissionMode::Build), ("a", PermissionMode::Auto)] {
        let mut state = planned();
        answer(&mut state, key);
        assert_eq!(done(&mut state), build(mode));
        assert_eq!((state.view.mode, state.view.input.as_str()), (mode, ""));

        let mut state = planned();
        click(&mut state, &format!("plan:{key}"));
        assert_eq!(done(&mut state), build(mode));
    }
}

#[test]
fn e_puts_the_plan_in_the_prompt_as_text() {
    let mut state = planned();
    answer(&mut state, "e");
    assert_eq!(state.view.input, plan().to_string());
    assert_eq!(done(&mut state), []);

    let mut state = planned();
    state.view.input = "half a thought".to_owned();
    click(&mut state, "plan:e");
    assert_eq!(state.view.input, "half a thought");
}

#[test]
fn anything_else_that_is_written_is_a_message() {
    let mut state = planned();
    answer(&mut state, "keep the old table");
    assert_eq!(
        done(&mut state),
        [SessionAction::from_message("keep the old table".to_owned())]
    );
}

#[test]
fn escape_puts_the_plan_away_and_twice_goes_back_in_the_session() {
    let mut state = planned();
    press(&mut state, KeyCode::Esc);
    assert_eq!(done(&mut state), [SessionAction::PutPlanAway("c-1".to_owned())]);
    change(&mut state, "c-1", PlanState::PutAway);
    shots::snapshot_screen("plan_away", &mut state, 120, 40);
    assert_eq!(state.view.mode, PermissionMode::Plan);
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Rewind);
}

#[test]
fn a_plan_that_was_put_away_comes_back_at_the_end() {
    let mut state = planned();
    change(&mut state, "c-1", PlanState::PutAway);
    click(&mut state, "plan:show:c-1");
    assert_eq!(done(&mut state), [SessionAction::ShowPlan("c-1".to_owned())]);
    answer(&mut state, "/plan");
    let again = [
        SessionAction::SetMode(PermissionMode::Plan),
        SessionAction::ShowPlan("c-1".to_owned()),
    ];
    assert_eq!(done(&mut state), again);
    change(&mut state, "c-1", PlanState::Open);
    let plans = |item: &&TranscriptItem| matches!(item, TranscriptItem::Plan { .. });
    assert_eq!(state.view.transcript.iter().filter(plans).count(), 1);
    assert!(state.view.transcript.last().as_ref().is_some_and(plans));
}

#[test]
fn an_accepted_plan_becomes_the_todo_list() {
    let mut state = planned();
    state.view.mode = PermissionMode::Build;
    accept(&mut state, PermissionMode::Build);
    let steps: Vec<_> = state.view.todo.iter().map(|step| step.status).collect();
    let (first, later) = (TodoStatus::InProgress, TodoStatus::Pending);
    assert_eq!(steps, [first, later, later, later]);
    let shown = frame::rows(&mut state, 120, 40).join("\n");
    assert!(shown.contains("mode · Plan → Build"), "{shown}");
    assert!(shown.contains("todo  0 of 4"), "{shown}");
    assert!(!shown.contains("Build the plan."), "{shown}");
    assert_eq!(state.view.turns(), 2);

    state.apply_event(Event::ToolCall {
        session_id: ID.to_owned(),
        call_id: "c-2".to_owned(),
        name: "todo".to_owned(),
        input: serde_json::json!({"items": [
            {"text": "Add a table for the ids of events", "status": "done"},
            {"text": "Store the id", "status": "in_progress"},
        ]}),
    });
    let shown = frame::rows(&mut state, 120, 40).join("\n");
    assert!(shown.contains("todo  1 of 2"), "{shown}");
    now(&mut state, MemberState::Idle);
    shots::snapshot_screen("plan_accepted", &mut state, 120, 40);
}

#[test]
fn going_back_before_the_build_takes_its_steps_away() {
    let mut state = planned();
    accept(&mut state, PermissionMode::Auto);
    now(&mut state, MemberState::Idle);
    state.apply_event(Event::SessionRewound {
        session_id: ID.to_owned(),
        turn: 1,
        message_id: "m-2".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    change(&mut state, "c-1", PlanState::Open);
    assert!(state.view.todo.is_empty());
    let shown = frame::rows(&mut state, 120, 40).join("\n");
    assert!(shown.contains("build it") && !shown.contains("todo"), "{shown}");
}

#[test]
fn a_model_at_work_in_plan_mode_is_planning() {
    let mut state = planned();
    say(&mut state, "m-3", "keep the old table");
    now(&mut state, MemberState::Thinking);
    let shown = frame::rows(&mut state, 120, 40).join("\n");
    assert!(shown.contains("planning"), "{shown}");
    answer(&mut state, "y");
    assert!(!done(&mut state).contains(&SessionAction::BuildPlan("c-1".to_owned())));
}
