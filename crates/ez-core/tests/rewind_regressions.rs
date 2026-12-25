//! Checkpoints stay on the blocking threads, one file has one key, and a failed rewind can be tried again.

#[cfg(unix)]
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
#[cfg(unix)]
use std::sync::Arc;
use std::sync::Mutex;

use ez_core::{
    AllowTrustedGate, CallPlace, CheckpointStore, Controls, EventBus, PermissionRules, Session, SessionSetup,
    SessionStore, ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, Message, ToolSpec};
use ez_protocol::{Event, ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-rewind-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(path.join("project/src")).is_ok());
        for (file, text) in [("src/a.txt", "one"), ("src/b.txt", "two")] {
            assert!(std::fs::write(path.join("project").join(file), text).is_ok());
        }
        Self(path)
    }

    fn root(&self) -> PathBuf {
        self.0.join("project").canonicalize().unwrap_or_default()
    }

    fn state(&self) -> PathBuf {
        self.0.join("state")
    }

    fn setup(&self, cwd: PathBuf, bus: EventBus) -> SessionSetup {
        SessionSetup {
            id: "s-1".to_owned(),
            cwd,
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            rules: PermissionRules::default(),
            effort: Effort::Medium,
            system_prompt: String::new(),
            bus,
            log: SessionStore::open(self.state()).ok(),
        }
    }

    fn session(&self, cwd: PathBuf, bus: EventBus) -> Session {
        Session::start(self.setup(cwd, bus))
    }

    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root().join(name)).ok()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Tools {
    state: PathBuf,
    steer: Mutex<Option<Controls>>,
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, input: Value, place: CallPlace) -> ToolResult {
        let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        if name == "write" {
            // The before snapshot is on disk before the tool changes the file.
            let saved = std::fs::read_dir(self.state.join("s-1.files"))
                .map(|entries| {
                    entries
                        .flatten()
                        .any(|entry| std::fs::read(entry.path()).ok().as_deref() == Some(b"one".as_slice()))
                })
                .unwrap_or(false);
            assert!(saved, "the before content is on disk before the write");
            assert!(std::fs::write(place.cwd.join(text("path")), text("content")).is_ok());
        } else {
            let done = Command::new("/bin/sh")
                .args(["-c", &text("command")])
                .current_dir(&place.cwd)
                .status();
            assert!(done.is_ok_and(|status| status.success()), "{name}");
        }
        if let Some(controls) = self.steer.lock().ok().and_then(|mut steer| steer.take()) {
            controls.steer("use tabs");
        }
        ToolResult::Ok { output: json!("ok") }
    }
}

fn write(path: &str, content: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "write".to_owned(),
        input: json!({ "path": path, "content": content }),
    }
}

fn shell(command: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": command }),
    }
}

async fn run(session: &mut Session, place: &Place, ask: &str, steps: Vec<FakeTurn>) -> TurnEnd {
    let mut script = steps;
    script.push(FakeTurn::Text(vec![format!("did {ask}")]));
    session
        .run_turn(
            ask,
            &FakeProvider::new(script),
            &Tools {
                state: place.state(),
                steer: Mutex::default(),
            },
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn checkpoints_do_not_block_the_runtime() {
    let dir = std::env::temp_dir().join(format!("ez-rewind-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let fifo = dir.join("a.txt");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|status| status.success())
    );
    let writer = std::thread::spawn({
        let fifo = fifo.clone();
        move || {
            let mut file = std::fs::File::create(fifo).ok();
            if let Some(file) = file.as_mut() {
                let _ = file.write_all(b"before");
            }
        }
    });
    let store = CheckpointStore::open(dir.join("files"));
    store.begin_turn("m-1", "first");
    let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let record = store.record_before_async(fifo);
    let tick = tokio::spawn({
        let order = Arc::clone(&order);
        async move {
            if let Ok(mut order) = order.lock() {
                order.push("tick");
            }
        }
    });
    record.await;
    if let Ok(mut order) = order.lock() {
        order.push("record");
    }
    let _ = tick.await;
    let _ = writer.join();
    assert_eq!(
        order.lock().map(|order| order.clone()).unwrap_or_default(),
        ["tick", "record"],
        "the runtime ran another task while the file was read"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn a_non_canonical_cwd_gives_one_change_for_a_write_and_a_command() {
    let place = Place::new("cwd");
    let root = place.root();
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = place.session(root.join("src").join(".."), bus);
    assert_eq!(session.cwd, root, "the session canonicalizes its cwd");
    assert_eq!(
        run(&mut session, &place, "one", vec![write("src/../src/a.txt", "written")]).await,
        TurnEnd::Done("did one".to_owned())
    );
    assert_eq!(
        run(&mut session, &place, "two", vec![shell("echo command > src/a.txt")]).await,
        TurnEnd::Done("did two".to_owned())
    );

    let changes = session.checkpoints.changes_since(0);
    assert_eq!(changes.len(), 1, "one file has one key");
    assert_eq!(changes[0].path, root.join("src/a.txt"));
    let mut paths = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::FilesChanged { files, .. } = event {
            paths = files.into_iter().map(|file| file.path).collect();
        }
    }
    assert_eq!(paths, ["src/a.txt"], "the screen sees a relative path");
    assert!(session.rewind(0).await);
    assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_file_resolves_to_its_target() {
    let place = Place::new("symlink");
    let root = place.root();
    assert!(std::os::unix::fs::symlink(root.join("src/a.txt"), root.join("link.txt")).is_ok());
    let store = CheckpointStore::default();
    store.begin_turn("m-1", "first");
    let link = root.join("link.txt");
    store.record_before(&link);
    assert!(std::fs::write(&link, "written").is_ok());
    store.record_after(&link);
    let changes = store.changes_since(0);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, root.join("src/a.txt"), "the real file has the key");
}

async fn two_turns(place: &Place, bus: EventBus) -> Session {
    let mut session = place.session(place.root(), bus);
    for (ask, a, b) in [("one", "1", "2"), ("two", "3", "4")] {
        assert_eq!(
            run(
                &mut session,
                place,
                ask,
                vec![write("src/a.txt", a), write("src/b.txt", b)]
            )
            .await,
            TurnEnd::Done(format!("did {ask}"))
        );
    }
    session
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_put_back_keeps_the_snapshots() {
    let place = Place::new("retry");
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = two_turns(&place, bus).await;

    let a = place.root().join("src/a.txt");
    use std::os::unix::fs::PermissionsExt;
    assert!(std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o444)).is_ok());
    assert!(!session.rewind(0).await, "a file could not be put back");
    assert_eq!(session.checkpoints.turns().len(), 2, "the turns stay");
    assert_eq!(place.file("src/a.txt").as_deref(), Some("3"));
    assert_eq!(
        place.file("src/b.txt").as_deref(),
        Some("two"),
        "the other file was put back"
    );
    let changes = session.checkpoints.changes_since(0);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, a);
    assert_eq!(changes[0].before.as_deref(), Some(b"one".as_slice()));
    let mut told = String::new();
    let mut rewound = false;
    while let Ok(event) = events.try_recv() {
        match event {
            Event::SessionError { message, retryable, .. } => {
                told = message;
                assert!(!retryable);
            }
            Event::SessionRewound { .. } => rewound = true,
            _ => {}
        }
    }
    assert!(!rewound, "a failed rewind is not recorded");
    assert!(told.contains("src/a.txt") && told.contains("try"), "{told}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_retry_after_a_failed_put_back_works() {
    let place = Place::new("retry-again");
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = two_turns(&place, bus).await;

    let a = place.root().join("src/a.txt");
    use std::os::unix::fs::PermissionsExt;
    assert!(std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o444)).is_ok());
    assert!(!session.rewind(0).await, "a file could not be put back");

    assert!(std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o644)).is_ok());
    assert!(session.rewind(0).await, "the retry works");
    assert_eq!(place.file("src/a.txt").as_deref(), Some("one"));
    assert_eq!(place.file("src/b.txt").as_deref(), Some("two"));
    assert!(session.checkpoints.turns().is_empty());
    let kept: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::SessionRewound { kept, .. } => Some(kept),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        kept.is_empty(),
        "a file already at its before content is not changed outside: {kept:?}"
    );
}

#[tokio::test]
async fn a_steered_message_does_not_shift_turns_when_adopting() {
    let place = Place::new("steered");
    let root = place.root();
    let mut session = place.session(root.clone(), EventBus::default());
    assert_eq!(
        run(&mut session, &place, "one", vec![write("src/a.txt", "1")]).await,
        TurnEnd::Done("did one".to_owned())
    );
    let tools = Tools {
        state: place.state(),
        steer: Mutex::new(Some(session.controls())),
    };
    let script = vec![write("src/a.txt", "2"), FakeTurn::Text(vec!["did two".to_owned()])];
    let end = session
        .run_turn(
            "two",
            &FakeProvider::new(script),
            &tools,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(end, TurnEnd::Done("did two".to_owned()));

    let _ = std::fs::remove_dir_all(place.state().join("s-1.files"));
    drop(session);
    let events = SessionStore::open(place.state())
        .and_then(|store| store.load("s-1"))
        .unwrap_or_default();
    let mut session = Session::resume(place.setup(root, EventBus::default()), &events);
    assert_eq!(
        session.checkpoints.turns().len(),
        2,
        "the steered message is not a turn"
    );
    assert!(session.rewind(1).await);
    let asked: Vec<&str> = session
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::User { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, ["one"], "the conversation goes back to turn 1");
}
