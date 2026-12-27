//! What a command does to the files can be taken back like an edit.
#![cfg(unix)]

use std::path::{Path, PathBuf};

use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, SessionStore, ToolExecutor,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, ToolSpec};
use ez_protocol::{Event, FileKind, ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Runs `shell` calls for real, in `/bin/sh`.
struct Shell;

impl ToolExecutor for Shell {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let line = input.get("command").and_then(Value::as_str).unwrap_or_default();
        let done = tokio::process::Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(&place.cwd)
            .status()
            .await;
        assert!(done.is_ok_and(|status| status.success()), "{line}");
        ToolResult::Ok { output: json!("") }
    }
}

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-commands-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        for (file, text) in [
            ("project/keep.txt", "keep"),
            ("project/src/a.txt", "one\ntwo\n"),
            ("project/src/b.txt", "bee"),
            ("project/.gitignore", "*.log\n"),
            ("project/old.log", "log"),
        ] {
            let file = path.join(file);
            assert!(file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()));
            assert!(std::fs::write(file, text).is_ok());
        }
        Self(path)
    }

    fn root(&self) -> PathBuf {
        self.0.join("project").canonicalize().unwrap_or_default()
    }

    fn session(&self, bus: EventBus) -> Session {
        Session::start(SessionSetup {
            id: "s-1".to_owned(),
            cwd: self.root(),
            model: ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
            rules: PermissionRules::default(),
            effort: Effort::Medium,
            system_prompt: String::new(),
            bus,
            log: SessionStore::open(self.0.join("state")).ok(),
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(root: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(root.join(file)).ok()
}

async fn turn(session: &mut Session, line: &str) {
    let provider = FakeProvider::new(vec![
        FakeTurn::Tool {
            name: "shell".to_owned(),
            input: json!({ "command": line }),
        },
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    session
        .run_turn(line, &provider, &Shell, &AllowTrustedGate, CancellationToken::new())
        .await;
}

#[tokio::test]
async fn deleting_changing_and_creating_are_taken_back() {
    let place = Place::new("all");
    let root = place.root();
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = place.session(bus);
    turn(
        &mut session,
        "rm -r src && echo new > new.txt && echo changed > keep.txt && rm old.log",
    )
    .await;
    assert_eq!(read(&root, "src/a.txt"), None);
    let mut last_files = || {
        let mut files = None;
        while let Ok(event) = events.try_recv() {
            if let Event::FilesChanged { files: now, .. } = event {
                files = Some(now.into_iter().map(|file| (file.path, file.kind)).collect::<Vec<_>>());
            }
        }
        files
    };
    let expected = [
        ("keep.txt", FileKind::Modified),
        ("new.txt", FileKind::Added),
        ("src/a.txt", FileKind::Deleted),
        ("src/b.txt", FileKind::Deleted),
    ];
    let expected = expected.map(|(path, kind)| (path.to_owned(), kind)).to_vec();
    assert_eq!(last_files(), Some(expected));
    assert!(session.rewind(0).await);
    assert_eq!(last_files(), Some(Vec::new()), "nothing is listed as changed any more");
    assert_eq!(read(&root, "src/a.txt").as_deref(), Some("one\ntwo\n"));
    assert_eq!(read(&root, "src/b.txt").as_deref(), Some("bee"));
    assert_eq!(read(&root, "keep.txt").as_deref(), Some("keep"));
    assert_eq!(read(&root, "new.txt"), None);
    assert_eq!(read(&root, "old.log"), None, "ignored files are not kept");
    assert!(!root.join(".git").exists(), "the project gets no repository");
}

#[tokio::test]
async fn each_turn_is_taken_back_by_itself_and_the_users_own_changes_stay() {
    let place = Place::new("turns");
    let root = place.root();
    let mut session = place.session(EventBus::default());
    turn(&mut session, "echo first > keep.txt").await;
    turn(&mut session, "echo second > keep.txt && echo x > src/b.txt").await;
    assert!(std::fs::write(root.join("src/b.txt"), "mine").is_ok());
    assert!(session.rewind(1).await);
    assert_eq!(read(&root, "keep.txt").as_deref(), Some("first\n"));
    assert_eq!(read(&root, "src/b.txt").as_deref(), Some("mine"));
}

#[tokio::test]
async fn a_repository_of_the_project_is_left_alone() {
    let place = Place::new("repository");
    let root = place.root();
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git").args(args).current_dir(&root).output();
        done.map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default()
    };
    git(&["init", "-q"]);
    let before = git(&["status", "--porcelain"]);
    let mut session = place.session(EventBus::default());
    turn(&mut session, "echo x > keep.txt").await;
    assert_eq!(git(&["status", "--porcelain"]), before);
    assert_eq!(git(&["count-objects"]).split(' ').next(), Some("0"));
    assert!(session.rewind(0).await);
    assert_eq!(read(&root, "keep.txt").as_deref(), Some("keep"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_that_a_command_removed_or_made_does_not_become_a_text_file() {
    let place = Place::new("links");
    let root = place.root();
    assert!(std::os::unix::fs::symlink("keep.txt", root.join("old-link")).is_ok());
    let mut session = place.session(EventBus::default());
    turn(
        &mut session,
        "rm old-link && ln -s missing.txt new-link && echo x > new.txt",
    )
    .await;
    let changes = session.checkpoints.changes_since(0);
    let outside = |name: &str| {
        let change = changes.iter().find(|change| change.path == root.join(name));
        change.map(|change| change.changed_outside)
    };
    assert_eq!((outside("old-link"), outside("new-link")), (Some(true), Some(true)));
    assert!(session.rewind(0).await);
    assert_eq!(
        read(&root, "old-link"),
        None,
        "the name in the link is not a text to put back"
    );
    assert!(root.join("new-link").is_symlink());
    assert_eq!(read(&root, "new.txt"), None);
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_that_a_command_swapped_for_a_link_is_not_written_through() {
    let place = Place::new("swapped");
    let (root, outside) = (place.root(), place.0.join("outside"));
    assert!(std::fs::create_dir(&outside).is_ok());
    let mut session = place.session(EventBus::default());
    turn(&mut session, "rm -r src && ln -s ../outside src").await;
    let changes = session.checkpoints.changes_since(0);
    assert!(changes.iter().all(|change| change.path.starts_with(&root)));

    assert!(!session.rewind(0).await, "the files have no folder to go back to");
    assert!(std::fs::read_dir(&outside).is_ok_and(|mut files| files.next().is_none()));

    assert!(std::fs::remove_file(root.join("src")).is_ok());
    assert!(session.rewind(0).await, "with the link gone they do");
    assert_eq!(read(&root, "src/b.txt").as_deref(), Some("bee"));
}

/// Runs the command, then the user presses escape before it returns.
struct StoppedShell(CancellationToken);

impl ToolExecutor for StoppedShell {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, input: Value, place: CallPlace) -> ToolResult {
        let _ = Shell.execute(name, input, place).await;
        self.0.cancel();
        ToolResult::Error {
            message: ez_core::history::STOPPED.to_owned(),
        }
    }
}

#[tokio::test]
async fn a_command_stopped_halfway_is_taken_back() {
    let place = Place::new("stopped");
    let root = place.root();
    let mut session = place.session(EventBus::default());
    let provider = FakeProvider::new(vec![FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": "echo changed > keep.txt && rm src/a.txt" }),
    }]);
    let cancel = CancellationToken::new();
    session
        .run_turn(
            "go",
            &provider,
            &StoppedShell(cancel.clone()),
            &AllowTrustedGate,
            cancel,
        )
        .await;
    assert_eq!(read(&root, "keep.txt").as_deref(), Some("changed\n"));
    assert!(session.rewind(0).await);
    assert_eq!(read(&root, "keep.txt").as_deref(), Some("keep"));
    assert_eq!(read(&root, "src/a.txt").as_deref(), Some("one\ntwo\n"));
}
