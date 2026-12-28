//! However a turn ends, the next message can be sent.

use std::sync::Mutex;

use ez_core::history::{STOPPED, messages_from_events};
use ez_core::{
    AllowTrustedGate, ApprovalGate, CallPlace, Controls, EventBus, PermissionRules, Session, SessionSetup,
    ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec, UNREADABLE};
use ez_protocol::{ApprovalReply, Event, MemberState, ModelId, PermissionMode, Question, ToolResult};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

/// Remembers what ran, and stops the turn when `stop` is called.
struct Tools {
    ran: Mutex<Vec<String>>,
    stop: CancellationToken,
    /// Steers with this while a `long` tool runs.
    steer: Mutex<Option<Controls>>,
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, _input: Value, place: CallPlace) -> ToolResult {
        if let Ok(mut ran) = self.ran.lock() {
            ran.push(name.to_owned());
        }
        if name == "stop" {
            self.stop.cancel();
        }
        let steer = self.steer.lock().ok().and_then(|mut steer| steer.take());
        if let Some(controls) = steer {
            controls.steer_now("use tabs");
            place.cancel.cancelled().await;
        }
        ToolResult::Ok { output: json!("ran") }
    }
}

/// A person who never answers.
struct Silent;

impl ApprovalGate for Silent {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        std::future::pending().await
    }
}

/// Says "always", and counts how often it was asked.
#[derive(Default)]
struct Always {
    asked: Mutex<u32>,
}

impl ApprovalGate for Always {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        if let Ok(mut asked) = self.asked.lock() {
            *asked += 1;
        }
        ApprovalReply::AllowAlways
    }
}

fn setup(bus: EventBus, allow: &[&str]) -> SessionSetup {
    SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            // Asks about commands on every system, with a sandbox or without.
            mode: PermissionMode::Ask,
            allow: allow.iter().map(|rule| (*rule).to_owned()).collect(),
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    }
}

fn open(allow: &[&str]) -> (Session, UnboundedReceiver<Event>, Tools) {
    let bus = EventBus::default();
    let events = bus.subscribe();
    let tools = Tools {
        ran: Mutex::default(),
        stop: CancellationToken::new(),
        steer: Mutex::default(),
    };
    (Session::start(setup(bus, allow)), events, tools)
}

fn drain(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    let mut out = Vec::new();
    while let Ok(event) = events.try_recv() {
        out.push(event);
    }
    out
}

fn tool(name: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input: json!({}),
    }
}

fn text(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

fn busy() -> FakeTurn {
    FakeTurn::Error {
        message: "busy".to_owned(),
        retryable: true,
    }
}

/// Every call in the conversation has exactly one result, right after the reply that made it.
fn assert_answered(messages: &[Message]) {
    for (at, message) in messages.iter().enumerate() {
        let Message::Model { calls, .. } = message else {
            continue;
        };
        for (offset, call) in calls.iter().enumerate() {
            let next = messages.get(at + 1 + offset);
            assert!(
                matches!(next, Some(Message::Tool { call_id, .. }) if *call_id == call.call_id),
                "{} has no result: {messages:?}",
                call.call_id
            );
        }
    }
}

#[tokio::test]
async fn stopping_between_tools_leaves_a_conversation_that_can_go_on() {
    let (mut session, mut events, tools) = open(&["*"]);
    let provider = FakeProvider::new(vec![tool("stop"), text("hello again")]);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, tools.stop.clone())
        .await;
    assert_eq!(end, TurnEnd::Stopped);
    assert_answered(&session.messages);
    let seen = drain(&mut events);
    assert!(seen.iter().any(|event| matches!(event, Event::TurnStopped { .. })));
    assert!(!seen.iter().any(|event| matches!(event, Event::SessionError { .. })));

    let end = session
        .run_turn("again", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("hello again".to_owned()));
}

#[tokio::test]
async fn stopping_works_while_a_question_is_open() {
    let (mut session, mut events, tools) = open(&[]);
    let provider = FakeProvider::new(vec![tool("shell")]);
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let watch = async {
        while let Some(event) = events.recv().await {
            if matches!(
                event,
                Event::Status {
                    state: MemberState::NeedsYou,
                    ..
                }
            ) {
                stop.cancel();
                return;
            }
        }
    };
    let (end, ()) = tokio::join!(session.run_turn("go", &provider, &tools, &Silent, cancel), watch);
    assert_eq!(end, TurnEnd::Stopped);
    assert!(tools.ran.lock().is_ok_and(|ran| ran.is_empty()));
    assert_answered(&session.messages);
}

#[tokio::test(start_paused = true)]
async fn a_dropped_request_is_sent_again_before_the_user_hears_of_a_failure() {
    let (mut session, mut events, tools) = open(&[]);
    let provider = FakeProvider::new(vec![busy(), busy(), text("made it")]);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("made it".to_owned()));
    let seen = drain(&mut events);
    let tries: Vec<u32> = seen
        .iter()
        .filter_map(|event| match event {
            Event::SessionRetrying { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(tries, [1, 2]);
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_reported_once_and_can_be_tried_again() {
    let (mut session, mut events, tools) = open(&[]);
    let provider = FakeProvider::new(vec![busy(), busy(), busy(), busy(), text("made it")]);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Failed("busy".to_owned()));
    let errors = drain(&mut events)
        .iter()
        .filter(|event| matches!(event, Event::SessionError { .. }))
        .count();
    assert_eq!(errors, 1);

    let end = session
        .continue_turn(&provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("made it".to_owned()));
    let asked = session
        .messages
        .iter()
        .filter(|m| matches!(m, Message::User { .. }))
        .count();
    assert_eq!(asked, 1, "trying again does not repeat the message");
}

#[tokio::test]
async fn a_call_with_unreadable_arguments_goes_back_to_the_model_without_asking() {
    let (mut session, _events, tools) = open(&[]);
    let broken = FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ UNREADABLE: "{\"command\":" }),
    };
    let provider = FakeProvider::new(vec![broken, text("sorry, done")]);
    let end = session
        .run_turn("go", &provider, &tools, &Silent, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("sorry, done".to_owned()));
    assert!(tools.ran.lock().is_ok_and(|ran| ran.is_empty()));
}

#[tokio::test]
async fn a_resumed_session_holds_the_conversation_the_live_one_did() {
    let (mut session, mut events, tools) = open(&["*"]);
    let provider = FakeProvider::new(vec![tool("read"), tool("stop"), text("later")]);
    session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, tools.stop.clone())
        .await;
    let log = drain(&mut events);
    assert_eq!(messages_from_events(&log), session.messages);

    let mut resumed = Session::resume(setup(EventBus::default(), &["*"]), &log);
    assert_eq!(resumed.messages, session.messages);
    resumed
        .run_turn("more", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    let ids: Vec<String> = provider
        .requests()
        .into_iter()
        .map(|request| request.message_id)
        .collect();
    let mut unique = ids.clone();
    unique.dedup();
    assert_eq!(ids, unique, "a resumed session never reuses a message id");
}

#[tokio::test]
async fn a_note_left_during_the_last_reply_is_still_read() {
    let (mut session, _events, tools) = open(&[]);
    session.controls().steer("use tabs");
    let provider = FakeProvider::new(vec![text("ok"), text("never asked")]);
    session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert!(session.messages.contains(&Message::User {
        text: "use tabs".to_owned()
    }));
}

#[test]
fn a_reader_that_falls_far_behind_still_gets_every_event() {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    for _ in 0..5_000 {
        bus.publish(&Event::TurnStopped {
            session_id: "s-1".to_owned(),
        });
    }
    assert_eq!(drain(&mut events).len(), 5_000);
}

#[test]
fn an_unanswered_call_says_why() {
    let call = Event::ToolCall {
        session_id: "s-1".to_owned(),
        call_id: "c-1".to_owned(),
        name: "shell".to_owned(),
        input: json!({}),
    };
    let last = messages_from_events(&[call]).pop();
    assert!(matches!(
        last,
        Some(Message::Tool { result: ToolResult::Error { message }, .. }) if message == STOPPED
    ));
}

#[tokio::test]
async fn always_ends_with_the_turn_it_was_said_in() {
    let (mut session, _events, tools) = open(&[]);
    let gate = Always::default();
    for expected in [1, 2] {
        let provider = FakeProvider::new(vec![tool("shell"), tool("shell"), tool("shell"), text("done")]);
        session
            .run_turn("go", &provider, &tools, &gate, CancellationToken::new())
            .await;
        assert!(gate.asked.lock().is_ok_and(|asked| *asked == expected));
    }
}

#[tokio::test]
async fn steering_now_stops_the_step_and_not_the_turn() {
    let (mut session, mut events, tools) = open(&["*"]);
    if let Ok(mut steer) = tools.steer.lock() {
        *steer = Some(session.controls());
    }
    let provider = FakeProvider::new(vec![tool("long"), text("with tabs then")]);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("with tabs then".to_owned()));
    let note = Message::User {
        text: "use tabs".to_owned(),
    };
    let asked = provider.requests();
    assert_eq!(asked.len(), 2);
    assert_eq!(
        asked[1].messages.last(),
        Some(&note),
        "the next request ends with the note"
    );
    assert_answered(&session.messages);
    assert_eq!(messages_from_events(&drain(&mut events)), session.messages);
}

#[tokio::test]
async fn steering_now_takes_an_open_question_away() {
    let (mut session, mut events, tools) = open(&[]);
    let provider = FakeProvider::new(vec![tool("shell"), text("no shell then")]);
    let controls = session.controls();
    let watch = async {
        while let Some(event) = events.recv().await {
            if matches!(
                event,
                Event::Status {
                    state: MemberState::NeedsYou,
                    ..
                }
            ) {
                controls.steer_now("without the shell");
                return;
            }
        }
    };
    let turn = session.run_turn("go", &provider, &tools, &Silent, CancellationToken::new());
    let (end, ()) = tokio::join!(turn, watch);
    assert_eq!(end, TurnEnd::Done("no shell then".to_owned()));
    assert!(tools.ran.lock().is_ok_and(|ran| ran.is_empty()));
}

#[tokio::test]
async fn a_note_left_when_the_turn_is_stopped_is_not_lost() {
    let (mut session, _events, tools) = open(&["*"]);
    let controls = session.controls();
    let provider = FakeProvider::new(vec![tool("stop")]);
    controls.steer("first note");
    let turn = session.run_turn("go", &provider, &tools, &AllowTrustedGate, tools.stop.clone());
    assert_eq!(turn.await, TurnEnd::Stopped);
    controls.steer("too late");
    assert_eq!(controls.take_notes(), ["too late"]);
    assert!(session.messages.contains(&Message::User {
        text: "first note".to_owned()
    }));
}
