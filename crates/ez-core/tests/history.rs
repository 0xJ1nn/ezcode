//! Going back and compacting change files and conversation together, and hold after a restart.

use std::path::{Path, PathBuf};

use ez_core::{
    AllowTrustedGate, CallPlace, CompactEnd, EventBus, Session, SessionSetup, SessionStore, ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{Event, FileKind, MemberState, ModelId, PermissionRules, TokenUsage, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Write;

impl ToolExecutor for Write {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let _ = std::fs::write(place.cwd.join(text("path")), text("content"));
        ToolResult::Ok { output: json!("ok") }
    }
}

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-history-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(root.join("proj"));
        Self(root)
    }

    fn setup(&self, bus: EventBus) -> SessionSetup {
        SessionSetup {
            id: "s-1".to_owned(),
            cwd: self.0.join("proj"),
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            rules: PermissionRules::default(),
            effort: ez_protocol::Effort::Medium,
            system_prompt: "Be brief.".to_owned(),
            bus,
            log: self.store(),
        }
    }

    fn store(&self) -> Option<SessionStore> {
        SessionStore::open(self.0.join("logs")).ok()
    }

    /// Closes the session and opens it again from disk, as a restart does.
    fn restart(&self, session: Session) -> Session {
        drop(session);
        let events = self
            .store()
            .and_then(|store| store.load("s-1").ok())
            .unwrap_or_default();
        Session::resume(self.setup(EventBus::default()), &events)
    }

    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.path(name)).ok()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join("proj").join(name)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &str, content: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "write".to_owned(),
        input: json!({ "path": path, "content": content }),
    }
}

async fn turn(session: &mut Session, ask: &str, steps: Vec<FakeTurn>) {
    let mut script = steps;
    script.push(FakeTurn::Text(vec![format!("did {ask}")]));
    let end = session
        .run_turn(
            ask,
            &FakeProvider::new(script),
            &Write,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(end, TurnEnd::Done(format!("did {ask}")));
}

fn asked(session: &Session) -> Vec<&str> {
    session
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::User { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Turn 1 makes a.txt, turn 2 changes it and makes b.txt, turn 3 changes it again.
async fn three_turns(place: &Place) -> Session {
    let mut session = Session::start(place.setup(EventBus::default()));
    turn(&mut session, "one", vec![write("a.txt", "1")]).await;
    turn(&mut session, "two", vec![write("a.txt", "2"), write("b.txt", "2")]).await;
    turn(&mut session, "three", vec![write("a.txt", "3")]).await;
    session
}

#[tokio::test]
async fn going_back_takes_files_and_conversation_with_it() {
    let place = Place::new("both");
    let mut session = three_turns(&place).await;
    assert!(session.rewind(1).await);
    assert_eq!((place.file("a.txt").as_deref(), place.file("b.txt")), (Some("1"), None));
    assert_eq!(asked(&session), ["one"]);
    assert!(!session.rewind(1).await, "there is nothing after turn 1 any more");

    turn(&mut session, "other", vec![write("a.txt", "4")]).await;
    assert_eq!(asked(&session), ["one", "other"]);
    assert_eq!(session.checkpoints.turns().last().map(|point| point.turn), Some(2));
    assert!(session.rewind(0).await);
    assert_eq!((place.file("a.txt"), asked(&session).len()), (None, 0));
}

#[tokio::test]
async fn going_back_works_after_a_restart_and_stays_after_the_next() {
    let place = Place::new("restart");
    let session = three_turns(&place).await;
    let mut session = place.restart(session);
    assert_eq!(session.checkpoints.turns().len(), 3);
    assert!(session.rewind(2).await);
    assert_eq!(place.file("a.txt").as_deref(), Some("2"));
    let live = session.messages.clone();
    let session = place.restart(session);
    assert_eq!(session.messages, live);
    assert_eq!(asked(&session), ["one", "two"]);
    assert_eq!(session.checkpoints.turns().len(), 2);
}

#[tokio::test]
async fn a_file_changed_by_someone_else_is_never_overwritten() {
    let place = Place::new("outside");
    let mut session = three_turns(&place).await;
    let _ = std::fs::write(place.path("b.txt"), "mine");
    assert!(session.rewind(1).await);
    assert_eq!(place.file("a.txt").as_deref(), Some("1"));
    assert_eq!(place.file("b.txt").as_deref(), Some("mine"));

    let between = Place::new("between");
    let mut session = Session::start(between.setup(EventBus::default()));
    turn(&mut session, "one", vec![write("a.txt", "1")]).await;
    let _ = std::fs::write(between.path("a.txt"), "mine");
    turn(&mut session, "two", vec![write("a.txt", "2")]).await;
    assert!(session.rewind(0).await);
    assert_eq!(
        between.file("a.txt").as_deref(),
        Some("2"),
        "going back would lose my change"
    );
}

#[tokio::test]
async fn a_session_without_checkpoints_can_still_take_the_conversation_back() {
    let place = Place::new("old");
    let session = three_turns(&place).await;
    let _ = std::fs::remove_dir_all(place.0.join("logs/s-1.files"));
    let mut session = place.restart(session);
    assert!(session.rewind(1).await);
    assert_eq!(asked(&session), ["one"]);
    assert_eq!(place.file("a.txt").as_deref(), Some("3"));
}

#[tokio::test]
async fn compacting_goes_on_from_the_models_own_summary() {
    let place = Place::new("compact");
    let mut session = three_turns(&place).await;
    let provider = FakeProvider::new(vec![FakeTurn::Text(vec![
        "We counted ".to_owned(),
        "to three.".to_owned(),
    ])]);
    let end = session.compact(&provider, &Write, CancellationToken::new()).await;
    assert_eq!(end, CompactEnd::Done);
    assert_eq!(session.messages.len(), 2);
    assert!(asked(&session)[0].ends_with("We counted to three."));

    let live = session.messages.clone();
    let mut session = place.restart(session);
    assert_eq!(session.messages, live);
    turn(&mut session, "four", Vec::new()).await;
    assert!(session.rewind(2).await, "a rewind reaches past the summary");
    assert_eq!(asked(&session), ["one", "two"]);
}

#[tokio::test]
async fn a_failed_summary_changes_nothing() {
    let place = Place::new("fail");
    let mut session = three_turns(&place).await;
    let before = session.messages.clone();
    for script in [
        FakeTurn::Text(vec!["  ".to_owned()]),
        FakeTurn::Error {
            message: "down".to_owned(),
            retryable: true,
        },
    ] {
        let end = session
            .compact(&FakeProvider::new(vec![script]), &Write, CancellationToken::new())
            .await;
        assert!(matches!(end, CompactEnd::Failed(_)));
        assert_eq!(session.messages, before);
    }
    let mut empty = Session::start(Place::new("none").setup(EventBus::default()));
    let end = empty
        .compact(&FakeProvider::new(Vec::new()), &Write, CancellationToken::new())
        .await;
    assert_eq!(end, CompactEnd::Nothing);
}

#[tokio::test]
async fn a_fork_is_a_session_of_its_own() {
    let place = Place::new("fork");
    let session = three_turns(&place).await;
    drop(session);
    let store = place.store();
    assert!(store.as_ref().is_some_and(|store| store.fork("s-1", "s-2").is_ok()));
    let listed = store.as_ref().map(SessionStore::list).unwrap_or_default();
    let told: Vec<(&str, u64)> = listed.iter().map(|saved| (saved.title.as_str(), saved.turns)).collect();
    assert_eq!(told, [("one", 3), ("one", 3)], "a list tells the same of both");
    let events = store.and_then(|store| store.load("s-2").ok()).unwrap_or_default();
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| match event {
        Event::MessageUser { session_id, .. } | Event::SessionStarted { session_id, .. } => session_id == "s-2",
        _ => true,
    }));
    assert!(Path::new(&place.0.join("logs/s-2.files/turn-3.json")).exists());
}

#[tokio::test]
async fn every_change_tells_what_differs_from_the_start() {
    let place = Place::new("files");
    let _ = std::fs::write(place.path("old.txt"), "a\nb\n");
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = Session::start(place.setup(bus));
    turn(
        &mut session,
        "one",
        vec![write("old.txt", "a\nB\nc\n"), write("new.txt", "x\n")],
    )
    .await;
    let mut last = || {
        let mut files = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Event::FilesChanged { files: now, .. } = event {
                files = now;
            }
        }
        files
            .into_iter()
            .map(|file| (file.path, file.kind, file.added, file.removed))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        last(),
        [
            ("new.txt".to_owned(), FileKind::Added, 1, 0),
            ("old.txt".to_owned(), FileKind::Modified, 2, 1),
        ]
    );
    turn(&mut session, "two", vec![write("old.txt", "a\nb\n")]).await;
    assert_eq!(last().len(), 1, "a file that is as it was is not a change");
    assert!(session.rewind(0).await);
    assert!(last().is_empty());
}

#[tokio::test]
async fn a_turn_that_was_cut_off_ends_before_the_next_message() {
    let place = Place::new("cut-off");
    let mut session = Session::start(place.setup(EventBus::default()));
    turn(&mut session, "one", vec![]).await;
    drop(session);
    let whole = place
        .store()
        .and_then(|store| store.load("s-1").ok())
        .unwrap_or_default();
    let idle = |event: &Event| {
        matches!(
            event,
            Event::Status {
                state: MemberState::Idle,
                ..
            }
        )
    };
    let end = whole.iter().position(idle).unwrap_or(whole.len());
    let asked = |event: &Event| matches!(event, Event::MessageUser { .. });
    let start = whole.iter().position(asked).unwrap_or(whole.len());

    for (log, cut_off) in [(&whole[..=start], true), (&whole[..end], true), (&whole[..], false)] {
        let bus = EventBus::default();
        let mut events = bus.subscribe();
        let mut session = Session::resume(place.setup(bus), log);
        turn(&mut session, "two", vec![]).await;
        let first = events.try_recv().ok();
        assert_eq!(first.as_ref().is_some_and(idle), cut_off, "{first:?}");
        turn(&mut session, "three", vec![]).await;
        let ends = std::iter::from_fn(|| events.try_recv().ok()).filter(idle).count();
        assert_eq!(ends, 2, "each of the two turns ends once");
    }
}

#[tokio::test]
async fn a_resumed_call_cut_off_by_a_crash_has_its_result_saved_and_stays_in_order() {
    let place = Place::new("cut-call");
    let Some(store) = place.store() else { return };
    let events = [
        Event::MessageUser {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            text: "go".to_owned(),
            images: Vec::new(),
        },
        Event::ToolCall {
            session_id: "s-1".to_owned(),
            call_id: "c-1".to_owned(),
            name: "write".to_owned(),
            input: json!({ "path": "a.txt", "content": "1" }),
        },
        Event::MessageDone {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            usage: TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
            truncated: false,
            model: None,
        },
    ];
    if let Ok(mut log) = store.open_log("s-1") {
        for event in &events {
            assert!(log.append(event).is_ok());
        }
    }
    let loaded = store.load("s-1").unwrap_or_default();
    let mut session = Session::resume(place.setup(EventBus::default()), &loaded);
    let provider = FakeProvider::new(vec![FakeTurn::Text(vec!["again".to_owned()])]);
    let end = session
        .continue_turn(&provider, &Write, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("again".to_owned()));
    let logged = store.load("s-1").unwrap_or_default();
    assert!(
        logged.iter().any(|event| matches!(
            event,
            Event::ToolResultEvent { call_id, result: ToolResult::Error { message }, .. }
                if call_id == "c-1" && message == ez_core::history::STOPPED
        )),
        "{logged:?}"
    );
    let resumed = Session::resume(place.setup(EventBus::default()), &logged);
    let call = resumed.messages.iter().position(
        |message| matches!(message, Message::Model { calls, .. } if calls.iter().any(|call| call.call_id == "c-1")),
    );
    let result = resumed
        .messages
        .iter()
        .position(|message| matches!(message, Message::Tool { call_id, .. } if call_id == "c-1"));
    let reply = resumed
        .messages
        .iter()
        .position(|message| matches!(message, Message::Model { text, .. } if text == "again"));
    assert_eq!(result, call.map(|at| at + 1), "{:?}", resumed.messages);
    assert!(
        reply.is_some_and(|at| result.is_some_and(|result| at > result)),
        "{:?}",
        resumed.messages
    );
}
