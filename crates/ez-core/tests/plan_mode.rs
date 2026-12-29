//! Plan mode: what the model may do and is told, and what becomes of its plan.

use std::path::Path;
use std::sync::{Arc, Mutex};

use ez_core::{
    AllowTrustedGate, CallCheck, CallPlace, Decision, EventBus, Session, SessionSetup, ToolExecutor, TurnEnd,
    check_permission,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{Effort, Event, ModelId, PermissionMode, PermissionRules, Plan, PlanState, PlanStep, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const ON: &str = "Plan mode is on";
const OFF: &str = "Plan mode is off";

/// Says yes to every call, and keeps the names of those that ran.
#[derive(Default)]
struct Tools(Mutex<Vec<String>>);

impl Tools {
    fn ran(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|mut ran| std::mem::take(&mut *ran))
            .unwrap_or_default()
    }
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        if let Ok(mut ran) = self.0.lock() {
            ran.push(name.to_owned());
        }
        ToolResult::Ok { output: json!("fine") }
    }
}

fn heard(bus: &EventBus) -> Arc<Mutex<Vec<Event>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&events);
    bus.read_with(move |event| {
        if let Ok(mut events) = keep.lock() {
            events.push(event.clone());
        }
        true
    });
    events
}

fn text(said: &str) -> FakeTurn {
    FakeTurn::Text(vec![said.to_owned()])
}

fn call(name: &str, input: Value) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input,
    }
}

fn plan(say: &str) -> FakeTurn {
    let steps = json!([{ "text": "One source of time", "file": "src/clock.rs" }, { "text": "Read it everywhere" }]);
    call("plan", json!({ "say": say, "steps": steps, "check": "cargo test" }))
}

fn last_plan(events: &[Event]) -> Option<Plan> {
    events.iter().rev().find_map(|event| match event {
        Event::PlanChanged { plan, .. } => Some(plan.clone()),
        _ => None,
    })
}

struct Room {
    session: Session,
    events: Arc<Mutex<Vec<Event>>>,
    tools: Tools,
}

fn setup(mode: PermissionMode, bus: EventBus) -> SessionSetup {
    SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode,
            ..PermissionRules::default()
        },
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    }
}

impl Room {
    fn new(mode: PermissionMode) -> Self {
        let bus = EventBus::default();
        let events = heard(&bus);
        Self {
            session: Session::start(setup(mode, bus)),
            events,
            tools: Tools::default(),
        }
    }

    async fn say(&mut self, text: &str, turns: Vec<FakeTurn>) -> TurnEnd {
        let provider = FakeProvider::new(turns);
        let cancel = CancellationToken::new();
        self.session
            .run_turn(text, &provider, &self.tools, &AllowTrustedGate, cancel)
            .await
    }

    async fn build(&mut self, id: &str) -> Option<TurnEnd> {
        let provider = FakeProvider::new(vec![text("built")]);
        let cancel = CancellationToken::new();
        self.session
            .build_plan(id, &provider, &self.tools, &AllowTrustedGate, cancel)
            .await
    }

    fn mode(&self, mode: PermissionMode) {
        self.session.controls().set_mode(mode);
    }

    fn events(&self) -> Vec<Event> {
        self.events.lock().map(|events| events.clone()).unwrap_or_default()
    }

    /// Everything that became of plans, oldest first.
    fn plans(&self) -> Vec<(String, PlanState)> {
        let plans = self.events().into_iter().filter_map(|event| match event {
            Event::PlanChanged { plan_id, state, .. } => Some((plan_id, state)),
            _ => None,
        });
        plans.collect()
    }

    fn last_plan(&self) -> (String, PlanState) {
        self.plans().pop().unwrap_or((String::new(), PlanState::PutAway))
    }

    /// What the model reads that names Plan mode: true where it begins.
    fn told(&self) -> Vec<bool> {
        let texts = self.session.messages.iter().map(|message| format!("{message:?}"));
        texts
            .flat_map(|text| {
                let mut found: Vec<(usize, bool)> = text.match_indices(ON).map(|(at, _)| (at, true)).collect();
                found.extend(text.match_indices(OFF).map(|(at, _)| (at, false)));
                found.sort_unstable();
                found.into_iter().map(|(_, on)| on)
            })
            .collect()
    }
}

fn decide(mode: PermissionMode, name: &str, input: &Value) -> &'static str {
    let rules = PermissionRules {
        mode,
        allow: vec!["*".to_owned()],
        deny: vec!["read secret/*".to_owned()],
        ..PermissionRules::default()
    };
    let call = CallCheck {
        name,
        input,
        cwd: Path::new("/work"),
        untrusted: name == "web",
        sandbox: true,
    };
    match check_permission(&rules, call) {
        Decision::Allow | Decision::Fenced => "run",
        Decision::Ask(_) | Decision::Check(_) => "ask",
        Decision::Deny { .. } => "deny",
    }
}

#[test]
fn it_reads_and_asks_and_no_rule_lets_it_change_anything() {
    let calls = [
        ("read", json!({ "path": "src/lib.rs" }), "run"),
        ("search", json!({ "pattern": "clock" }), "run"),
        ("git", json!({ "action": "diff" }), "run"),
        ("plan", json!({}), "run"),
        ("web", json!({ "url": "https://docs.rs" }), "ask"),
        ("read", json!({ "path": "secret/a" }), "deny"),
        ("edit", json!({ "path": "src/lib.rs" }), "deny"),
        ("write", json!({ "path": "new.rs" }), "deny"),
        ("shell", json!({ "command": "ls" }), "deny"),
        ("git", json!({ "action": "commit" }), "deny"),
        ("git", json!({}), "deny"),
        ("tracker__close_issue", json!({}), "ask"),
    ];
    for (name, input, wanted) in calls {
        assert_eq!(decide(PermissionMode::Plan, name, &input), wanted, "{name} {input}");
    }
    for mode in [
        PermissionMode::Ask,
        PermissionMode::Build,
        PermissionMode::Auto,
        PermissionMode::Bypass,
    ] {
        assert_eq!(decide(mode, "plan", &json!({})), "deny", "{mode:?}");
    }
}

#[tokio::test]
async fn a_plan_ends_the_turn_and_the_model_hears_of_the_mode_once() {
    let mut room = Room::new(PermissionMode::Plan);
    let turns = vec![
        call("write", json!({ "path": "a" })),
        call("read", json!({ "path": "a" })),
        plan("Why."),
        text("more"),
    ];
    let end = room.say("fix the timer", turns).await;
    let whole = "Why.\n\n1. One source of time (src/clock.rs)\n2. Read it everywhere\n\nChecked by: cargo test";
    assert_eq!(end, TurnEnd::Done(whole.to_owned()));
    assert_eq!(room.tools.ran(), ["read", "plan"]);
    assert_eq!(room.last_plan().1, PlanState::Open);
    assert_eq!(room.told(), [true]);
    let said = |event: &Event| matches!(event, Event::MessageUser { text, .. } if text == "fix the timer");
    assert!(room.events().iter().any(said), "nobody reads the note but the model");

    room.mode(PermissionMode::Build);
    room.say("something else", vec![text("sure")]).await;
    assert_eq!(room.told(), [true, false]);
    assert_eq!(room.last_plan().1, PlanState::PutAway);
}

#[tokio::test]
async fn a_taken_plan_is_built_in_the_mode_of_the_session() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("Why.")]).await;
    let (id, _) = room.last_plan();
    assert_eq!(room.build(&id).await, None, "still in Plan mode");
    room.mode(PermissionMode::Auto);
    assert_eq!(room.build(&id).await, Some(TurnEnd::Done("built".to_owned())));
    let PlanState::Accepted { mode, message_id } = room.last_plan().1 else {
        assert_eq!(room.last_plan().1, PlanState::Open, "it is accepted");
        return;
    };
    assert_eq!(mode, PermissionMode::Auto);
    let sent = room.events().into_iter().find_map(|event| match event {
        Event::MessageUser {
            message_id: id, text, ..
        } if id == message_id => Some(text),
        _ => None,
    });
    assert!(sent.is_some_and(|text| text.contains("1. One source of time (src/clock.rs)")));
    assert_eq!(room.build(&id).await, None, "once");
    assert_eq!(room.build("c-unknown").await, None);
}

#[tokio::test]
async fn a_plan_is_put_away_shown_again_and_replaced() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("One.")]).await;
    let (first, _) = room.last_plan();
    room.session.put_plan_away(&first);
    room.session.put_plan_away(&first);
    assert_eq!(room.plans().len(), 2, "the second time nothing happens");
    room.session.show_plan(&first);
    assert_eq!(room.last_plan(), (first.clone(), PlanState::Open));
    room.say("smaller", vec![plan("Two.")]).await;
    let plans = room.plans();
    assert_eq!(plans[3], (first, PlanState::PutAway));
    assert_eq!((plans.len(), &plans[4].1), (5, &PlanState::Open));
}

#[tokio::test]
async fn a_plan_the_user_changed_is_the_one_the_model_reads() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("Why.")]).await;
    let (id, _) = room.last_plan();
    let mut changed = Plan {
        say: "Why.".to_owned(),
        steps: vec![PlanStep {
            text: "Only this".to_owned(),
            file: None,
        }],
        check: "cargo test".to_owned(),
    };
    let count = room.plans().len();
    room.session.edit_plan("c-unknown", changed.clone());
    room.session.edit_plan(
        &id,
        Plan {
            steps: Vec::new(),
            ..changed.clone()
        },
    );
    assert_eq!(room.plans().len(), count, "neither is taken");

    room.session.edit_plan(&id, changed.clone());
    room.session.edit_plan(&id, changed.clone());
    assert_eq!(room.plans().len(), count + 1, "the second time nothing happens");
    room.say("is that enough?", vec![text("Yes.")]).await;
    room.say("sure?", vec![text("Yes.")]).await;
    let read = |room: &Room| {
        let texts = room.session.messages.iter().map(|message| format!("{message:?}"));
        texts
            .filter(|text| text.contains("the user changed the plan") && text.contains("1. Only this"))
            .count()
    };
    assert_eq!(read(&room), 1, "the model hears of it once");

    changed.check = "look at it".to_owned();
    room.session.edit_plan(&id, changed);
    room.mode(PermissionMode::Build);
    room.build(&id).await;
    let sent = room.events().into_iter().rev().find_map(|event| match event {
        Event::MessageUser { text, .. } => Some(text),
        _ => None,
    });
    assert!(sent.is_some_and(|text| text.contains("1. Only this") && text.contains("look at it")));
}

#[tokio::test]
async fn going_back_before_the_work_opens_the_plan_again() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("Why.")]).await;
    let (id, _) = room.last_plan();
    room.mode(PermissionMode::Build);
    room.build(&id).await;
    assert!(room.session.rewind(1).await);
    assert_eq!(room.last_plan(), (id.clone(), PlanState::Open));

    let bus = EventBus::default();
    let events = heard(&bus);
    let mut opened = Session::resume(setup(PermissionMode::Build, bus), &room.events());
    opened.put_plan_away(&id);
    let put_away = |event: &Event| {
        matches!(
            event,
            Event::PlanChanged {
                state: PlanState::PutAway,
                ..
            }
        )
    };
    assert!(
        events.lock().is_ok_and(|events| events.iter().any(put_away)),
        "it was open after the restart"
    );
    assert!(room.session.rewind(0).await);
    room.session.put_plan_away(&id);
    assert_eq!(room.last_plan().1, PlanState::Open, "the plan is gone with its turn");
}

#[tokio::test]
async fn rewinding_past_an_edit_puts_the_plan_back_and_says_so() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("Why.")]).await;
    let (id, _) = room.last_plan();
    room.say("what else", vec![text("Nothing.")]).await;
    let original = last_plan(&room.events());
    assert!(original.is_some(), "a plan was written");
    let Some(original) = original else {
        return;
    };
    let mut changed = original.clone();
    changed.say = "Why, changed.".to_owned();
    room.session.edit_plan(&id, changed);
    let before = room.events().len();
    assert!(room.session.rewind(1).await);
    assert_eq!(last_plan(&room.events()[before..]), Some(original));
}
#[tokio::test]
async fn a_summary_does_not_make_the_model_forget_the_mode() {
    let mut room = Room::new(PermissionMode::Plan);
    room.say("fix the timer", vec![plan("Why.")]).await;
    let provider = FakeProvider::new(vec![text("We plan.")]);
    room.session
        .compact(&provider, &room.tools, CancellationToken::new())
        .await;
    assert_eq!(room.told(), [true]);
    assert!(matches!(room.session.messages.last(), Some(Message::User { .. })));
}

#[tokio::test]
async fn the_command_of_the_user_runs() {
    let mut room = Room::new(PermissionMode::Plan);
    room.session
        .run_command("ls", &room.tools, CancellationToken::new())
        .await;
    assert_eq!(room.tools.ran(), ["shell"]);
}
