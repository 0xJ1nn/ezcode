//! A conversation that fills the model's context is compacted, and the turn goes on.

use ez_core::history::messages_from_events;
use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionMode, PermissionRules, Session, SessionSetup, ToolExecutor,
    TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Limits, Message, Provider, Request, ToolSpec};
use ez_protocol::{Event, MemberState, ModelId, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

/// A scripted model with a context of a known or unknown size.
struct Model {
    script: FakeProvider,
    compact_at: Option<u64>,
}

impl Model {
    fn new(compact_at: Option<u64>, script: Vec<FakeTurn>) -> Self {
        Self {
            script: FakeProvider::new(script),
            compact_at,
        }
    }

    fn asked(&self) -> Vec<Vec<Message>> {
        self.script
            .requests()
            .into_iter()
            .map(|request| request.messages)
            .collect()
    }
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

/// Every call returns 8000 letters, about 2000 tokens.
struct Long;

impl ToolExecutor for Long {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok {
            output: json!("y".repeat(8_000)),
        }
    }
}

fn open() -> (Session, UnboundedReceiver<Event>) {
    let bus = EventBus::default();
    let events = bus.subscribe();
    let setup = SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode: PermissionMode::Bypass,
            ..PermissionRules::default()
        },
        effort: ez_models::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    };
    (Session::start(setup), events)
}

async fn say(session: &mut Session, text: &str, model: &Model) -> TurnEnd {
    session
        .run_turn(text, model, &Long, &AllowTrustedGate, CancellationToken::new())
        .await
}

fn drain(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

/// A reply the provider counts as this many tokens.
fn reply(tokens: usize) -> FakeTurn {
    FakeTurn::Text(vec!["word ".to_owned(); tokens])
}

fn text(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

fn call() -> FakeTurn {
    FakeTurn::Tool {
        name: "read".to_owned(),
        input: json!({}),
    }
}

fn too_long() -> FakeTurn {
    FakeTurn::Error {
        message: "prompt is too long: 213462 tokens > 200000 maximum".to_owned(),
        retryable: false,
    }
}

fn user(message: &Message) -> &str {
    if let Message::User { text } = message { text } else { "" }
}

#[tokio::test]
async fn a_full_conversation_is_compacted_before_the_next_request() {
    let (mut session, mut events) = open();
    let model = Model::new(Some(1_000), vec![reply(1_000), text("We counted."), text("done")]);
    say(&mut session, "count", &model).await;
    assert_eq!(model.asked().len(), 1);
    assert_eq!(
        say(&mut session, "next", &model).await,
        TurnEnd::Done("done".to_owned())
    );

    let asked = model.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[1].len(), 4, "the summary is made from the whole conversation");
    assert_eq!(asked[2].len(), 2);
    assert!(user(&asked[2][0]).ends_with("We counted."));
    assert_eq!(user(&asked[2][1]), "next", "the last message stays word for word");
    assert_eq!(messages_from_events(&drain(&mut events)), session.messages);
}

#[tokio::test]
async fn a_turn_goes_on_after_compacting_and_a_call_keeps_its_result() {
    let (mut session, mut events) = open();
    // Six results of 2000 tokens reach the limit. A quarter of it stays: one call and its result.
    let mut script = vec![call(); 6];
    script.extend([text("We read."), text("done")]);
    let model = Model::new(Some(12_000), script);
    assert_eq!(
        say(&mut session, "read", &model).await,
        TurnEnd::Done("done".to_owned())
    );
    let kept = &session.messages;
    assert!(
        kept.iter()
            .any(|message| matches!(message, Message::User { text } if text == "read")),
        "the newest prompt stays word for word: {kept:?}"
    );
    let calls: Vec<&str> = kept
        .iter()
        .filter_map(|message| match message {
            Message::Model { calls, .. } => calls.first().map(|call| call.call_id.as_str()),
            _ => None,
        })
        .collect();
    let results: Vec<&str> = kept
        .iter()
        .filter_map(|message| match message {
            Message::Tool { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        calls.iter().any(|call_id| results.contains(call_id)),
        "a kept tool call keeps its result: {kept:?}"
    );
    assert!(matches!(kept.last(), Some(Message::Model { .. })));
    let events = drain(&mut events);
    assert_eq!(messages_from_events(&events), session.messages);
    let idle = |event: &&Event| {
        matches!(
            event,
            Event::Status {
                state: MemberState::Idle,
                ..
            }
        )
    };
    assert_eq!(
        events.iter().filter(idle).count(),
        1,
        "the turn did not rest in between"
    );
}

#[tokio::test]
async fn a_request_the_provider_finds_too_long_is_sent_again_after_compacting() {
    let (mut session, _events) = open();
    let script = vec![text("hello"), too_long(), text("We met."), text("done")];
    let model = Model::new(None, script);
    say(&mut session, "hi", &model).await;
    assert_eq!(
        say(&mut session, "next", &model).await,
        TurnEnd::Done("done".to_owned())
    );
    let asked = model.asked();
    assert_eq!(asked.len(), 4);
    assert!(user(&asked[3][0]).ends_with("We met."));
    assert!(
        matches!(asked[3].last(), Some(Message::User { text }) if text == "next"),
        "the newest prompt stays word for word even when the model size is unknown: {:?}",
        asked[3]
    );
}

#[tokio::test]
async fn a_conversation_that_stays_too_long_ends_the_turn() {
    let (mut session, _events) = open();
    let script = vec![text("hello"), too_long(), text("We met."), too_long()];
    let model = Model::new(None, script);
    say(&mut session, "hi", &model).await;
    let end = say(&mut session, "next", &model).await;
    assert!(matches!(end, TurnEnd::Failed(message) if message.contains("too long")));
    assert_eq!(model.asked().len(), 4);
}

#[tokio::test]
async fn a_newest_prompt_too_long_to_keep_stays_word_for_word() {
    let (mut session, _events) = open();
    let model = Model::new(Some(1_000), vec![reply(1_000), text("old summed."), text("done")]);
    say(&mut session, "first", &model).await;
    let long = format!("{} MARKER", "x".repeat(4_000));
    assert_eq!(say(&mut session, &long, &model).await, TurnEnd::Done("done".to_owned()));
    let asked = model.asked();
    assert_eq!(asked.len(), 3, "the first request, the summary and the next request");
    assert!(
        matches!(asked[1].last(), Some(Message::User { text }) if text.contains("Sum up this conversation")),
        "the summary was asked for"
    );
    assert!(
        asked[2]
            .iter()
            .any(|message| matches!(message, Message::User { text } if *text == long)),
        "the newest prompt is still word for word: {:?}",
        asked[2]
    );
    assert!(user(&asked[2][0]).ends_with("old summed."));
    assert!(
        asked[2].iter().all(|message| user(message) != "first"),
        "the old prompt was summarized"
    );
}

#[tokio::test]
async fn a_small_newest_prompt_stays_with_a_tool_result_larger_than_the_room() {
    let (mut session, mut events) = open();
    let model = Model::new(Some(1_000), vec![call(), text("We read."), text("done")]);
    assert_eq!(
        say(&mut session, "read", &model).await,
        TurnEnd::Done("done".to_owned())
    );
    assert!(
        session
            .messages
            .iter()
            .any(|message| matches!(message, Message::User { text } if text == "read")),
        "the small newest prompt stays word for word: {:?}",
        session.messages
    );
    assert_eq!(messages_from_events(&drain(&mut events)), session.messages);
}

#[tokio::test]
async fn a_long_prompt_with_only_a_little_history_is_not_summarized() {
    let (mut session, _events) = open();
    let model = Model::new(Some(1_000), vec![reply(100), text("done")]);
    say(&mut session, "first", &model).await;
    let long = "y".repeat(4_000);
    assert_eq!(say(&mut session, &long, &model).await, TurnEnd::Done("done".to_owned()));
    let asked = model.asked();
    assert_eq!(asked.len(), 2, "nothing worth summarizing, so no summary request");
    assert_eq!(user(&asked[1][0]), "first");
    assert!(matches!(&asked[1][1], Message::Model { .. }));
    assert!(matches!(asked[1].last(), Some(Message::User { text }) if *text == long));
}

#[tokio::test]
async fn a_conversation_too_long_to_sum_up_is_summed_up_with_shorter_results() {
    let (mut session, _events) = open();
    let script = vec![call(), too_long(), too_long(), text("We read."), text("done")];
    let model = Model::new(None, script);
    assert_eq!(
        say(&mut session, "read", &model).await,
        TurnEnd::Done("done".to_owned())
    );
    let asked = model.asked();
    let result = |messages: &[Message]| {
        messages.iter().find_map(|message| match message {
            Message::Tool {
                result: ToolResult::Ok { output },
                ..
            } => Some(output.to_string().len()),
            _ => None,
        })
    };
    assert_eq!(result(&asked[2]), Some(8_002));
    assert!(result(&asked[3]).is_some_and(|length| length < 2_100));
}
