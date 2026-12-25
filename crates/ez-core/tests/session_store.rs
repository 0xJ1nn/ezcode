//! The saved sessions: what is read again, and what happens when nothing can be written.

use std::path::PathBuf;

use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, SessionStore, ToolExecutor,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, ToolSpec};
use ez_protocol::{Event, ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!("") }
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ez-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn said(text: &str) -> Event {
    Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    }
}

#[test]
fn a_log_is_read_again_only_after_it_was_written_to() {
    let dir = folder("cached");
    let store = SessionStore::open(&dir);
    assert!(store.is_ok());
    let Ok(store) = store else { return };
    let log = store.open_log("s-1");
    assert!(log.is_ok());
    let Ok(mut log) = log else { return };
    assert!(log.append(&said("first")).is_ok());
    let turns = || store.list().first().map(|saved| (saved.title.clone(), saved.turns));
    assert_eq!(turns(), Some(("first".to_owned(), 1)));
    assert_eq!(turns(), Some(("first".to_owned(), 1)));
    assert!(log.append(&said("second")).is_ok());
    assert_eq!(turns(), Some(("first".to_owned(), 2)));
    assert!(store.delete("s-1").is_ok());
    assert_eq!(turns(), None);
    let _ = std::fs::remove_dir_all(dir);
}

fn spaced(event: &Event) -> String {
    let Ok(value) = serde_json::to_value(event) else {
        return String::new();
    };
    let Ok(pretty) = serde_json::to_string_pretty(&value) else {
        return String::new();
    };
    pretty
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_log_with_spaced_json_is_still_summarized() {
    let dir = folder("spaced");
    let store = SessionStore::open(&dir);
    assert!(store.is_ok());
    let Ok(store) = store else { return };
    let events = [
        Event::SessionStarted {
            session_id: "s-1".to_owned(),
            cwd: "/work/here".to_owned(),
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            at: "2026-01-02T03:04:05Z".to_owned(),
        },
        said("first line\nsecond line"),
        Event::ModelSwitched {
            session_id: "s-1".to_owned(),
            model: ModelId {
                provider: "other".to_owned(),
                id: "model".to_owned(),
            },
        },
        Event::MessageDelta {
            session_id: "s-1".to_owned(),
            message_id: "m-1".to_owned(),
            text: "ignored".to_owned(),
        },
        said("second"),
    ];
    let text: String = events.iter().map(|event| format!("{}\n", spaced(event))).collect();
    assert!(text.contains("\"type\": \"session.started\""), "{text}");
    assert!(std::fs::write(store.log_path("s-1"), text).is_ok());
    let listed = store.list();
    let saved = listed.first();
    assert_eq!(saved.map(|summary| summary.id.as_str()), Some("s-1"));
    assert_eq!(saved.map(|summary| summary.title.as_str()), Some("first line"));
    assert_eq!(saved.map(|summary| summary.cwd.as_str()), Some("/work/here"));
    assert_eq!(saved.map(|summary| summary.model.as_str()), Some("other/model"));
    assert_eq!(
        saved.map(|summary| summary.started_at.as_str()),
        Some("2026-01-02T03:04:05Z")
    );
    assert_eq!(saved.map(|summary| summary.turns), Some(2));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn session_ids_cannot_leave_the_sessions_folder() {
    let dir = folder("ids");
    let store = SessionStore::open(&dir);
    assert!(store.is_ok());
    let Some(store) = store.ok() else { return };
    for bad in [
        "",
        ".",
        "..",
        "../escape",
        "/tmp/escape",
        "a/b",
        "a\\b",
        ".hidden",
        "a..b",
    ] {
        let open = store.open_log(bad).err().map(|error| error.to_string());
        let load = store.load(bad).err().map(|error| error.to_string());
        let delete = store.delete(bad).err().map(|error| error.to_string());
        let fork = store.fork(bad, "target").err().map(|error| error.to_string());
        let fork_target = store.fork("source", bad).err().map(|error| error.to_string());
        for said in [open, load, delete, fork, fork_target].into_iter().flatten() {
            assert!(said.contains("invalid session id"), "{bad:?}: {said}");
        }
    }
    for good in ["s-1", "session_2", "has.dot"] {
        assert!(store.open_log(good).is_ok(), "{good}");
        assert!(store.load(good).is_ok_and(|events| events.is_empty()), "{good}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_session_that_cannot_be_saved_says_so_once_and_goes_on() {
    let dir = folder("full");
    let store = SessionStore::open(&dir);
    assert!(store.is_ok());
    // A folder in its place keeps the log from being opened.
    assert!(std::fs::create_dir_all(dir.join("s-1.jsonl")).is_ok());
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: store.ok(),
    });
    let provider = FakeProvider::new(vec![FakeTurn::Text(vec!["hi".to_owned()])]);
    let end = session
        .run_turn("go", &provider, &Tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, ez_core::TurnEnd::Done("hi".to_owned()));
    assert!(
        session
            .take_save_error()
            .is_some_and(|error| error.contains("s-1.jsonl"))
    );
    assert_eq!(session.take_save_error(), None);
    let _ = std::fs::remove_dir_all(dir);
}
