//! Sessions never hang or snapshot filesystem roots, and respect cancellation before running a shell command.

use std::sync::Mutex;

use ez_core::history::STOPPED;
use ez_core::{
    AllowTrustedGate, CallPlace, EventBus, PermissionMode, PermissionRules, Session, SessionSetup, SessionStore,
    ToolExecutor, TurnEnd,
};
use ez_models::ToolSpec;
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_protocol::{Event, ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct RecordingTools {
    ran: Mutex<Vec<String>>,
}

impl ToolExecutor for RecordingTools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        if let Ok(mut ran) = self.ran.lock() {
            ran.push(name.to_owned());
        }
        ToolResult::Ok { output: json!("ran") }
    }
}

fn setup(id: &str, cwd: std::path::PathBuf, store: SessionStore, bus: EventBus) -> SessionSetup {
    SessionSetup {
        id: id.to_owned(),
        cwd,
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode: PermissionMode::Build,
            ..PermissionRules::default()
        },
        effort: ez_models::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: Some(store),
    }
}

#[tokio::test]
async fn shell_turn_at_filesystem_root_skips_shadow_repo() {
    let dir = std::env::temp_dir().join(format!("ez-shadow-guard-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let Ok(store) = SessionStore::open(dir.clone()) else {
        assert!(dir.exists(), "session store should open");
        return;
    };
    let bus = EventBus::default();
    let root = std::path::PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" });
    let mut session = Session::start(setup("s-root", root, store, bus));
    let provider = FakeProvider::new(vec![
        FakeTurn::Tool {
            name: "shell".to_owned(),
            input: json!({ "command": "pwd" }),
        },
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    let tools = RecordingTools::default();
    let end = session
        .run_turn("test", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    assert_eq!(*tools.ran.lock().unwrap_or_else(|e| e.into_inner()), vec!["shell"]);
    assert!(
        !dir.join("shadow").exists(),
        "no shadow repository should be created for the filesystem root"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cancelled_own_command_does_not_execute_shell() {
    let dir = std::env::temp_dir().join(format!("ez-shadow-guard-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = dir.join("project");
    assert!(std::fs::create_dir_all(&project).is_ok());
    let Ok(store) = SessionStore::open(dir.join("sessions")) else {
        assert!(dir.join("sessions").exists(), "session store should open");
        return;
    };
    let bus = EventBus::default();
    let mut rx = bus.subscribe();
    let mut session = Session::start(setup("s-cancel", project, store, bus));
    let tools = RecordingTools::default();
    let cancel = CancellationToken::new();
    cancel.cancel();

    session.run_command("pwd", &tools, cancel).await;

    assert!(tools.ran.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    let mut saw_stopped = false;
    while let Ok(event) = rx.try_recv() {
        if let Event::ToolResultEvent {
            result: ToolResult::Error { message },
            ..
        } = event
            && message == STOPPED
        {
            saw_stopped = true;
        }
    }
    assert!(saw_stopped, "cancelled command should record a stopped tool result");
    let _ = std::fs::remove_dir_all(&dir);
}
