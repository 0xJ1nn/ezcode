//! A direct write or edit is undone, also in a file that git ignores.

use std::path::PathBuf;
use std::process::Command;

use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, SessionStore, ToolExecutor, TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Effort, ToolSpec};
use ez_protocol::{ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, place: CallPlace) -> ToolResult {
        let Some(rel) = input.get("path").and_then(Value::as_str) else {
            return ToolResult::Error {
                message: "no path".to_owned(),
            };
        };
        let content = input.get("content").and_then(Value::as_str).unwrap_or_default();
        let path = place.cwd.join(rel);
        if let Some(parent) = path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            return ToolResult::Error {
                message: error.to_string(),
            };
        }
        match std::fs::write(path, content) {
            Ok(()) => ToolResult::Ok { output: json!(rel) },
            Err(error) => ToolResult::Error {
                message: error.to_string(),
            },
        }
    }
}

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ez-ignored-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(std::fs::create_dir_all(root.join("proj")).is_ok());
        // On a Mac the folder for temporary files is behind a link.
        Self(root.canonicalize().unwrap_or(root))
    }

    fn root(&self) -> PathBuf {
        self.0.join("proj")
    }

    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root().join(name)).ok()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root().join(name);
        if let Some(parent) = path.parent() {
            assert!(std::fs::create_dir_all(parent).is_ok());
        }
        assert!(std::fs::write(path, text).is_ok());
    }

    fn git_init(&self) {
        let done = Command::new("git")
            .args(["init", "-q"])
            .current_dir(self.root())
            .status();
        assert!(done.is_ok_and(|status| status.success()));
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

fn tool(name: &str, path: &str, content: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input: json!({ "path": path, "content": content }),
    }
}

async fn change(session: &mut Session, mut script: Vec<FakeTurn>) {
    script.push(FakeTurn::Text(vec!["done".to_owned()]));
    let provider = FakeProvider::new(script);
    let end = session
        .run_turn(
            "change files",
            &provider,
            &Tools,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
}

#[tokio::test]
async fn an_edit_of_an_ignored_file_is_undone_and_no_script_of_the_project_runs() {
    let place = Place::new("git");
    place.git_init();
    place.write(".gitignore", "ignored.txt\nbuild/\n");
    place.write("ignored.txt", "old");
    // git runs this program when it reads the project's index.
    place.write("monitor.sh", "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n");
    let monitor = format!(
        "[core]\n\tfsmonitor = sh {}\n",
        place.root().join("monitor.sh").display()
    );
    let config = place.root().join(".git/config");
    let own = std::fs::read_to_string(&config).unwrap_or_default();
    assert!(std::fs::write(&config, own + &monitor).is_ok());
    let mut session = place.session(EventBus::default());
    let script = vec![
        tool("write", "ignored.txt", "new"),
        tool("write", "build/out.txt", "made"),
    ];
    change(&mut session, script).await;
    assert_eq!(place.file("ignored.txt").as_deref(), Some("new"));

    assert!(session.rewind(0).await);
    assert_eq!(place.file("ignored.txt").as_deref(), Some("old"));
    assert_eq!(place.file("build/out.txt"), None);
    assert_eq!(
        place.file("ran"),
        None,
        "a script named in the project's git settings ran"
    );
}

#[tokio::test]
async fn a_folder_without_a_repository_still_tracks_every_change() {
    let place = Place::new("plain");
    place.write(".gitignore", "ignored.txt\n");
    place.write("ignored.txt", "old");
    let mut session = place.session(EventBus::default());
    let script = vec![tool("write", "ignored.txt", "new"), tool("write", "tracked.txt", "new")];
    change(&mut session, script).await;
    let changed: Vec<PathBuf> = session
        .checkpoints
        .changes_since(0)
        .into_iter()
        .map(|change| change.path)
        .collect();
    assert_eq!(
        changed,
        vec![place.root().join("ignored.txt"), place.root().join("tracked.txt")]
    );
    assert!(session.rewind(0).await);
    assert_eq!(place.file("ignored.txt").as_deref(), Some("old"));
    assert_eq!(place.file("tracked.txt"), None);
}
