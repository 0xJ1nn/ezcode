//! Other models do what the user named them for, and go on when the chosen one does not answer.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ez_core::{
    AllowTrustedGate, CallPlace, CompactEnd, Connecting, EventBus, ModelSource, Session, SessionSetup, ToolExecutor,
    TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{AnyProvider, Limits, Message, Provider, Request, ToolSpec};
use ez_protocol::{Event, ModelId, ModelName, ModelRoutes, PermissionMode, PermissionRules, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

/// A scripted model with a window of its own.
struct Model {
    script: FakeProvider,
    compact_at: Option<u64>,
}

fn model(script: Vec<FakeTurn>) -> Arc<Model> {
    small(None, script)
}

fn small(compact_at: Option<u64>, script: Vec<FakeTurn>) -> Arc<Model> {
    Arc::new(Model {
        script: FakeProvider::new(script),
        compact_at,
    })
}

impl Provider for Model {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        self.script.stream(request)
    }

    fn limits(&self) -> Limits {
        Limits {
            compact_at: self.compact_at,
            ..Limits::default()
        }
    }
}

/// The models that can be reached, by name. Any other has no key.
struct Others(BTreeMap<&'static str, Arc<Model>>);

impl ModelSource for Others {
    fn connect<'a>(&'a self, model: &'a ModelId) -> Connecting<'a> {
        Box::pin(async move {
            match self.0.get(model.id.as_str()) {
                Some(found) => Ok(Arc::clone(found) as Arc<dyn AnyProvider>),
                None => Err(format!("no key for {model}.")),
            }
        })
    }
}

/// Every call works.
struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!("ran") }
    }
}

fn id(name: &str) -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: name.to_owned(),
    }
}

fn name(name: &str) -> ModelName {
    ModelName(id(name))
}

fn after(names: &[&str]) -> ModelRoutes {
    ModelRoutes {
        fallback: names.iter().map(|other| name(other)).collect(),
        ..ModelRoutes::default()
    }
}

fn open(routes: ModelRoutes, others: &[(&'static str, &Arc<Model>)]) -> (Session, UnboundedReceiver<Event>) {
    let bus = EventBus::default();
    let events = bus.subscribe();
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: id("chosen"),
        rules: PermissionRules {
            mode: PermissionMode::Auto,
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    });
    let others = others.iter().map(|(name, model)| (*name, Arc::clone(model))).collect();
    session.set_routes(routes, Arc::new(Others(others)));
    (session, events)
}

async fn say(session: &mut Session, chosen: &Arc<Model>, text: &str) -> TurnEnd {
    let cancel = CancellationToken::new();
    session
        .run_turn(text, chosen.as_ref(), &Tools, &AllowTrustedGate, cancel)
        .await
}

fn text(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

fn down() -> FakeTurn {
    FakeTurn::Error {
        message: "fake is down".to_owned(),
        retryable: false,
    }
}

/// Who stepped in for whom, and why.
fn steps(events: &mut UnboundedReceiver<Event>) -> Vec<(String, String, String)> {
    std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::ModelSteppedIn {
                model,
                instead_of,
                reason,
                ..
            } => Some((model.id, instead_of.id, reason)),
            _ => None,
        })
        .collect()
}

fn step(model: &str, instead_of: &str, reason: &str) -> (String, String, String) {
    (model.to_owned(), instead_of.to_owned(), reason.to_owned())
}

#[tokio::test]
async fn the_next_model_answers_the_rest_of_the_turn_and_no_longer() {
    let chosen = model(vec![down(), text("back again")]);
    let call = FakeTurn::Tool {
        name: "read".to_owned(),
        input: json!({ "path": "a.txt" }),
    };
    let second = model(vec![call, text("done")]);
    let (mut session, mut events) = open(after(&["second"]), &[("second", &second)]);
    let end = say(&mut session, &chosen, "go").await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    assert_eq!(steps(&mut events), [step("second", "chosen", "fake is down")]);
    let asked = second.script.requests();
    assert_eq!(asked.len(), 2, "both steps of the turn");
    assert!(asked.iter().all(|request| request.model == id("second")));
    assert_eq!(session.model, id("chosen"));
    let costs = session.take_turn_usage();
    assert_eq!(
        costs.iter().map(|(model, _)| model.id.as_str()).collect::<Vec<_>>(),
        ["second"]
    );
    let end = say(&mut session, &chosen, "and now").await;
    assert_eq!(end, TurnEnd::Done("back again".to_owned()));
    assert_eq!(steps(&mut events), []);
}

#[tokio::test]
async fn one_that_cannot_go_on_is_passed_over_and_named() {
    let chosen = model(vec![down()]);
    let tiny = small(Some(1), Vec::new());
    let last = model(vec![text("here")]);
    let (mut session, mut events) = open(after(&["nokey", "tiny", "last"]), &[("tiny", &tiny), ("last", &last)]);
    assert_eq!(
        say(&mut session, &chosen, "a longer message").await,
        TurnEnd::Done("here".to_owned())
    );
    let reason = "fake is down; no key for fake/nokey; fake/tiny cannot hold a conversation this long";
    assert_eq!(steps(&mut events), [step("last", "chosen", reason)]);
    assert!(tiny.script.requests().is_empty(), "nothing was summed up for it");
}

#[tokio::test]
async fn when_nobody_answers_the_turn_fails_with_every_reason() {
    let chosen = model(vec![down()]);
    let (mut session, mut events) = open(after(&["chosen", "nokey"]), &[]);
    let end = say(&mut session, &chosen, "go").await;
    assert_eq!(end, TurnEnd::Failed("fake is down; no key for fake/nokey".to_owned()));
    assert_eq!(steps(&mut events), []);
}

#[tokio::test(start_paused = true)]
async fn a_long_wait_is_left_to_a_turn_without_another_model() {
    let busy = || FakeTurn::RetryAfter {
        message: "fake is busy".to_owned(),
        retry_after_ms: 60_000,
    };
    let start = tokio::time::Instant::now();
    let chosen = model(vec![busy()]);
    let second = model(vec![text("here")]);
    let (mut session, mut events) = open(after(&["second"]), &[("second", &second)]);
    assert_eq!(say(&mut session, &chosen, "go").await, TurnEnd::Done("here".to_owned()));
    assert_eq!(steps(&mut events), [step("second", "chosen", "fake is busy")]);
    assert_eq!(start.elapsed(), Duration::ZERO);
    let chosen = model(vec![busy(), text("after a minute")]);
    let (mut session, _events) = open(ModelRoutes::default(), &[]);
    let end = say(&mut session, &chosen, "go").await;
    assert_eq!(end, TurnEnd::Done("after a minute".to_owned()));
    assert_eq!(start.elapsed(), Duration::from_secs(60));
}

#[tokio::test]
async fn a_conversation_that_is_too_long_is_not_an_outage() {
    let chosen = model(vec![FakeTurn::Error {
        message: "prompt is too long: 9 tokens > 8 maximum".to_owned(),
        retryable: false,
    }]);
    let second = model(vec![text("here")]);
    let (mut session, _events) = open(after(&["second"]), &[("second", &second)]);
    assert!(matches!(say(&mut session, &chosen, "go").await, TurnEnd::Failed(_)));
    assert!(second.script.requests().is_empty());
}

#[tokio::test]
async fn a_summary_is_written_by_its_own_model() {
    let routes = || ModelRoutes {
        summary: Some(name("writer")),
        ..ModelRoutes::default()
    };
    let chosen = model(vec![text("hello")]);
    let writer = model(vec![text("they said hello")]);
    let (mut session, mut events) = open(routes(), &[("writer", &writer)]);
    say(&mut session, &chosen, "hi").await;
    let end = session.compact(chosen.as_ref(), &Tools, CancellationToken::new()).await;
    assert_eq!(end, CompactEnd::Done);
    let mut seen = std::iter::from_fn(|| events.try_recv().ok());
    assert!(seen.any(|event| matches!(event, Event::MessageDone { model: Some(by), .. } if by == id("writer"))));
    assert!(matches!(session.messages.last(), Some(Message::User { text }) if text.ends_with("they said hello")));
    // Without an answer from it, the model of the session writes one.
    let chosen = model(vec![text("hello"), text("my own summary")]);
    let writer = model(vec![down()]);
    let (mut session, mut events) = open(routes(), &[("writer", &writer)]);
    say(&mut session, &chosen, "hi").await;
    let end = session.compact(chosen.as_ref(), &Tools, CancellationToken::new()).await;
    assert_eq!(end, CompactEnd::Done);
    assert_eq!(steps(&mut events), [step("chosen", "writer", "fake is down")]);
    assert!(matches!(session.messages.last(), Some(Message::User { text }) if text.ends_with("my own summary")));
}

#[tokio::test]
async fn a_step_is_checked_by_its_own_model_and_never_let_through_without_one() {
    let leaving = || FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": "npm install", "outside": "needs the network" }),
    };
    let routes = || ModelRoutes {
        check: Some(name("checker")),
        ..ModelRoutes::default()
    };
    let result = |events: &mut UnboundedReceiver<Event>| {
        std::iter::from_fn(|| events.try_recv().ok()).find_map(|event| match event {
            Event::ToolResultEvent { result, .. } => Some(result),
            _ => None,
        })
    };
    let chosen = model(vec![leaving(), text("ok")]);
    let checker = model(vec![text("NO: nobody asked for it")]);
    let (mut session, mut events) = open(routes(), &[("checker", &checker)]);
    say(&mut session, &chosen, "go").await;
    assert_eq!(checker.script.requests().len(), 1);
    assert!(matches!(result(&mut events), Some(ToolResult::Error { message }) if message.contains("nobody asked")));
    // Neither answers: the step does not run.
    let chosen = model(vec![leaving(), down(), text("ok")]);
    let checker = model(vec![down()]);
    let (mut session, mut events) = open(routes(), &[("checker", &checker)]);
    say(&mut session, &chosen, "go").await;
    assert!(
        matches!(result(&mut events), Some(ToolResult::Error { message }) if message.contains("could not be made"))
    );
}
