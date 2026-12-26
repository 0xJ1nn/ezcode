//! Rewinding a session takes back its own work, and not what another session did while its command ran.
#![cfg(unix)]

use std::path::PathBuf;

use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, SessionStore, ToolExecutor,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, ToolSpec};
use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify};
use tokio_util::sync::CancellationToken;

/// Runs `shell` in `/bin/sh` and `write` as it is, both for real.
struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, input: Value, place: CallPlace) -> ToolResult {
        let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        if name == "write" {
            assert!(std::fs::write(place.cwd.join(text("path")), text("content")).is_ok());
        } else {
            sh(&text("command"), &place).await;
        }
        ToolResult::Ok { output: json!("") }
    }
}

async fn sh(line: &str, place: &CallPlace) {
    let done = tokio::process::Command::new("/bin/sh")
        .args(["-c", line])
        .current_dir(&place.cwd)
        .status()
        .await;
    assert!(done.is_ok_and(|status| status.success()), "{line}");
}

/// What the other session does meanwhile.
enum Meanwhile {
    Calls(FakeTurn),
    Rewinds,
}

/// Runs a command, then lets another session work, then runs the rest of the command.
struct LongCommand<'a> {
    other: &'a Mutex<Session>,
    meanwhile: Meanwhile,
    rest: &'a str,
}

impl ToolExecutor for LongCommand<'_> {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let line = input.get("command").and_then(Value::as_str).unwrap_or_default();
        sh(line, &place).await;
        let mut other = self.other.lock().await;
        match &self.meanwhile {
            Meanwhile::Calls(call) => turn(&mut other, call.clone(), &Tools).await,
            Meanwhile::Rewinds => assert!(other.rewind(0).await),
        }
        sh(self.rest, &place).await;
        ToolResult::Ok { output: json!("") }
    }
}

/// Runs a command up to a point, tells so, and goes on once it may.
struct HalvedCommand<'a> {
    half_done: &'a Notify,
    go_on: &'a Notify,
    rest: &'a str,
}

impl ToolExecutor for HalvedCommand<'_> {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let line = input.get("command").and_then(Value::as_str).unwrap_or_default();
        sh(line, &place).await;
        self.half_done.notify_one();
        self.go_on.notified().await;
        sh(self.rest, &place).await;
        ToolResult::Ok { output: json!("") }
    }
}

struct Place {
    dir: PathBuf,
    store: Option<SessionStore>,
}

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ez-side-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(dir.join("project/part")).is_ok());
        assert!(std::fs::write(dir.join("project/keep.txt"), "keep").is_ok());
        let dir = dir.canonicalize().unwrap_or(dir);
        let store = SessionStore::open(dir.join("state")).ok();
        Self { dir, store }
    }

    fn setup(&self, id: &str, folder: &str) -> SessionSetup {
        SessionSetup {
            id: id.to_owned(),
            cwd: self.dir.join(folder),
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            rules: PermissionRules::default(),
            effort: Effort::Medium,
            system_prompt: String::new(),
            bus: EventBus::default(),
            log: self.store.clone(),
        }
    }

    fn session(&self, id: &str) -> Session {
        Session::start(self.setup(id, "project"))
    }

    fn reopened(&self, id: &str) -> Session {
        let events = self.store.as_ref().and_then(|store| store.load(id).ok());
        Session::resume(self.setup(id, "project"), &events.unwrap_or_default())
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join("project").join(file)).ok()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn shell(line: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": line }),
    }
}

fn write(path: &str, content: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: "write".to_owned(),
        input: json!({ "path": path, "content": content }),
    }
}

async fn turn<T: ToolExecutor>(session: &mut Session, call: FakeTurn, tools: &T) {
    let provider = FakeProvider::new(vec![call, FakeTurn::Text(vec!["done".to_owned()])]);
    session
        .run_turn("go", &provider, tools, &AllowTrustedGate, CancellationToken::new())
        .await;
}

/// The files a session says it changed, and whether a rewind would leave each one alone.
fn changed(session: &Session) -> Vec<(String, bool)> {
    let changes = session.checkpoints.changes_since(0);
    let name = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().into_owned());
    changes
        .iter()
        .map(|change| (name(&change.path).unwrap_or_default(), change.changed_outside))
        .collect()
}

fn file(name: &str, stays: bool) -> (String, bool) {
    (name.to_owned(), stays)
}

#[tokio::test]
async fn what_another_session_writes_during_a_command_is_not_the_commands() {
    let place = Place::new("write");
    let mut first = place.session("first");
    let second = Mutex::new(place.session("second"));
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Calls(write("theirs.txt", "theirs")),
        rest: "echo late > late.txt",
    };
    turn(&mut first, shell("echo mine > mine.txt"), &command).await;
    assert_eq!(changed(&first), [file("late.txt", false), file("mine.txt", false)]);
    assert!(first.rewind(0).await);
    assert_eq!(place.read("theirs.txt").as_deref(), Some("theirs"));
    assert_eq!((place.read("mine.txt"), place.read("late.txt")), (None, None));
    assert!(second.lock().await.rewind(0).await);
    assert_eq!(
        place.read("theirs.txt"),
        None,
        "the session that wrote it can take it back"
    );
}

#[tokio::test]
async fn an_earlier_change_does_not_make_a_later_one_of_another_session_its_own() {
    let place = Place::new("earlier");
    let mut first = place.session("first");
    turn(&mut first, write("keep.txt", "mine"), &Tools).await;
    let second = Mutex::new(place.session("second"));
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Calls(write("keep.txt", "theirs")),
        rest: "true",
    };
    turn(&mut first, shell("true"), &command).await;
    assert!(first.rewind(0).await);
    assert_eq!(place.read("keep.txt").as_deref(), Some("theirs"));
}

#[tokio::test]
async fn a_file_the_command_and_another_session_changed_stays() {
    let place = Place::new("both");
    let mut first = place.session("first");
    // The same folder by another name, as through a link.
    let second = Mutex::new(Session::start(place.setup("second", "project/part/..")));
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Calls(write("both.txt", "theirs")),
        rest: "echo more >> both.txt",
    };
    turn(&mut first, shell("echo mine > both.txt"), &command).await;
    assert_eq!(changed(&first), [file("both.txt", true)]);
    assert!(first.rewind(0).await);
    assert_eq!(place.read("both.txt").as_deref(), Some("theirsmore\n"));
}

#[tokio::test]
async fn a_file_that_changed_while_two_commands_ran_stays_also_after_a_restart() {
    let place = Place::new("commands");
    let mut first = place.session("first");
    let second = Mutex::new(place.session("second"));
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Calls(shell("echo theirs > theirs.txt")),
        rest: "echo late > late.txt",
    };
    turn(&mut first, shell("echo mine > mine.txt"), &command).await;
    drop((first, second));
    let mut first = place.reopened("first");
    let expected = [
        file("late.txt", false),
        file("mine.txt", false),
        file("theirs.txt", true),
    ];
    assert_eq!(changed(&first), expected);
    assert!(first.rewind(0).await);
    assert_eq!((place.read("mine.txt"), place.read("late.txt")), (None, None));
    assert_eq!(place.read("theirs.txt").as_deref(), Some("theirs\n"));
    let mut second = place.reopened("second");
    assert_eq!(changed(&second), [file("theirs.txt", true)]);
    assert!(second.rewind(0).await);
    assert_eq!(place.read("theirs.txt").as_deref(), Some("theirs\n"));
}

#[tokio::test]
async fn what_changed_before_and_after_two_commands_overlapped_is_taken_back() {
    let place = Place::new("partly");
    let (mut first, mut second) = (place.session("first"), place.session("second"));
    let (first_runs, second_runs, first_ended) = (Notify::new(), Notify::new(), Notify::new());
    let command = HalvedCommand {
        half_done: &first_runs,
        go_on: &second_runs,
        rest: "true",
    };
    let one = async {
        turn(&mut first, shell("echo x > before.txt"), &command).await;
        first_ended.notify_one();
    };
    let command = HalvedCommand {
        half_done: &second_runs,
        go_on: &first_ended,
        rest: "echo x > after.txt",
    };
    let other = async {
        first_runs.notified().await;
        turn(&mut second, shell("echo x > during.txt"), &command).await;
    };
    tokio::join!(one, other);
    assert_eq!(changed(&first), [file("before.txt", false), file("during.txt", true)]);
    assert_eq!(changed(&second), [file("after.txt", false), file("during.txt", true)]);
    assert!(first.rewind(0).await && second.rewind(0).await);
    assert_eq!((place.read("before.txt"), place.read("after.txt")), (None, None));
    assert_eq!(place.read("during.txt").as_deref(), Some("x\n"));
}

#[tokio::test]
async fn commands_of_a_folder_and_a_folder_inside_it_overlap_too() {
    let place = Place::new("inside");
    let mut first = place.session("first");
    let second = Mutex::new(Session::start(place.setup("second", "project/part")));
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Calls(shell("echo theirs > theirs.txt")),
        rest: "echo late > late.txt",
    };
    turn(&mut first, shell("true"), &command).await;
    assert_eq!(changed(&first), [file("late.txt", false), file("theirs.txt", true)]);
    assert_eq!(changed(&*second.lock().await), [file("theirs.txt", true)]);
}

#[tokio::test]
async fn what_another_session_takes_back_during_a_command_is_not_the_commands() {
    let place = Place::new("rewinds");
    let mut first = place.session("first");
    let second = Mutex::new(place.session("second"));
    turn(&mut *second.lock().await, write("keep.txt", "theirs"), &Tools).await;
    let command = LongCommand {
        other: &second,
        meanwhile: Meanwhile::Rewinds,
        rest: "true",
    };
    turn(&mut first, shell("echo mine > mine.txt"), &command).await;
    assert_eq!(changed(&first), [file("mine.txt", false)]);
    assert!(first.rewind(0).await);
    assert_eq!(place.read("keep.txt").as_deref(), Some("keep"));
}

#[tokio::test]
async fn commands_one_after_another_are_each_taken_back() {
    let place = Place::new("after");
    let (mut first, mut second) = (place.session("first"), place.session("second"));
    turn(&mut first, shell("echo mine > mine.txt"), &Tools).await;
    turn(&mut second, shell("echo theirs > theirs.txt"), &Tools).await;
    assert!(first.rewind(0).await && second.rewind(0).await);
    assert_eq!((place.read("mine.txt"), place.read("theirs.txt")), (None, None));
}
