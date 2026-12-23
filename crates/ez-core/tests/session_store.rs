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
