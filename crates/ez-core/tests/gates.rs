//! Gates that decide without a person say so, while a person's refusal still reads as theirs.

use ez_core::{
    AllowTrustedGate, ApprovalGate, CallPlace, DenyAllGate, EventBus, Session, SessionSetup, ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{
    ApprovalReply, Effort, Event, MemberState, ModelId, PermissionMode, PermissionRules, Question, ToolResult,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!("ok") }
    }
}

fn open(bus: EventBus) -> Session {
    Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode: PermissionMode::Ask,
            ..PermissionRules::default()
        },
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    })
}

fn drain(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

fn refused(session: &Session) -> Option<String> {
    session.messages.iter().find_map(|message| match message {
        Message::Tool {
            result: ToolResult::Error { message },
            ..
        } if message.contains("not run") || message.contains("the user said no") => Some(message.clone()),
        _ => None,
    })
}

fn shell(command: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": command }),
    }
}

#[tokio::test]
async fn a_headless_refusal_does_not_pretend_to_ask_and_names_the_flag() {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = open(bus);
    let provider = FakeProvider::new(vec![shell("npm install"), FakeTurn::Text(vec!["done".to_owned()])]);
    let end = session
        .run_turn("install", &provider, &Tools, &DenyAllGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    let seen = drain(&mut events);
    assert!(
        !seen.iter().any(|event| matches!(
            event,
            Event::Status {
                state: MemberState::NeedsYou,
                ..
            }
        )),
        "headless never asks the user: {seen:?}"
    );
    let message = refused(&session).unwrap_or_default();
    assert!(message.contains("headless mode cannot ask for approval"), "{message}");
    assert!(
        message.contains("npm install") && message.contains("--yes"),
        "{message}"
    );
}

#[tokio::test]
async fn a_trusted_gate_says_why_an_untrusted_call_was_refused() {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = open(bus);
    let provider = FakeProvider::new(vec![
        FakeTurn::Tool {
            name: "web".to_owned(),
            input: json!({ "action": "fetch", "url": "https://example.test" }),
        },
        FakeTurn::Tool {
            name: "read".to_owned(),
            input: json!({ "path": ".env" }),
        },
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    let end = session
        .run_turn("look", &provider, &Tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    let seen = drain(&mut events);
    assert!(
        !seen.iter().any(|event| matches!(
            event,
            Event::Status {
                state: MemberState::NeedsYou,
                ..
            }
        )),
        "the trusted gate decides by itself: {seen:?}"
    );
    let message = refused(&session).unwrap_or_default();
    assert!(message.contains("the user must approve .env"), "{message}");
    assert!(message.contains("untrusted"), "{message}");
}

struct Refuses;

impl ApprovalGate for Refuses {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        ApprovalReply::Deny
    }
}

#[tokio::test]
async fn an_interactive_refusal_still_shows_the_question_and_reads_as_the_users() {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = open(bus);
    let provider = FakeProvider::new(vec![shell("npm test"), FakeTurn::Text(vec!["done".to_owned()])]);
    let end = session
        .run_turn("test", &provider, &Tools, &Refuses, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    let seen = drain(&mut events);
    assert!(
        seen.iter().any(|event| matches!(
            event,
            Event::Status {
                state: MemberState::NeedsYou,
                ..
            }
        )),
        "the question reaches the screen"
    );
    assert_eq!(refused(&session).as_deref(), Some("the user said no to npm test"));
}
