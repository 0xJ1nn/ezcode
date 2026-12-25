//! Checkpoints leave writes outside the project alone and do not block on pipes.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::Command;

use ez_core::{
    AllowTrustedGate, CallPlace, CheckpointStore, EventBus, PermissionRules, Session, SessionSetup, SessionStore,
    ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, ToolSpec};
use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-rewind-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project")).is_ok());
        Self(path)
    }

    fn root(&self) -> PathBuf {
        self.0.join("project").canonicalize().unwrap_or_default()
    }

    fn state(&self) -> PathBuf {
        self.0.join("state")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let path = input.get("path").and_then(Value::as_str).unwrap_or_default();
        let content = input.get("content").and_then(Value::as_str).unwrap_or_default();
        assert!(std::fs::write(place.cwd.join(path), content).is_ok());
        ToolResult::Ok { output: json!("ok") }
    }
}

#[tokio::test]
async fn a_write_outside_the_project_leaves_no_copy_in_the_session() {
    let place = Place::new("outside");
    let outside = place.0.join("outside.txt");
    assert!(std::fs::write(&outside, "outside before").is_ok());
    let root = place.root();
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: root,
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: SessionStore::open(place.state()).ok(),
    });
    let provider = FakeProvider::new(vec![
        FakeTurn::Tool {
            name: "write".to_owned(),
            input: json!({ "path": "../outside.txt", "content": "outside after" }),
        },
        FakeTurn::Text(vec!["did one".to_owned()]),
    ]);
    assert_eq!(
        session
            .run_turn("one", &provider, &Tools, &AllowTrustedGate, CancellationToken::new())
            .await,
        TurnEnd::Done("did one".to_owned())
    );
    assert_eq!(std::fs::read_to_string(&outside).ok().as_deref(), Some("outside after"));
    assert!(session.checkpoints.changes_since(0).is_empty());
    let files = place.state().join("s-1.files");
    let copied = std::fs::read_dir(&files)
        .map(|entries| {
            entries.flatten().any(|entry| {
                std::fs::read(entry.path())
                    .ok()
                    .is_some_and(|content| content.windows(7).any(|part| part == b"outside"))
            })
        })
        .unwrap_or(false);
    assert!(!copied, "a file outside the project was copied into the session");
}

#[test]
fn a_pipe_in_the_project_does_not_block() {
    let dir = std::env::temp_dir().join(format!("ez-rewind-pipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let fifo = dir.join("pipe.txt");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|status| status.success())
    );
    let store = CheckpointStore::open(dir.join("files"));
    store.begin_turn("m-1", "first");
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        store.record_before(&fifo);
        store.record_after(&fifo);
        let _ = sender.send(store.changes_since(0).len());
    });
    let count = receiver.recv_timeout(std::time::Duration::from_secs(5));
    assert_eq!(count, Ok(0), "a pipe was recorded instead of left alone");
    let _ = worker.join();
    let _ = std::fs::remove_dir_all(&dir);
}
