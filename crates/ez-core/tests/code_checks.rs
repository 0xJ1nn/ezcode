//! What the model reads about its own changes: errors come with the call that made them, live and after a resume.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{CallPlace, Checking, CodeChecks, DenyAllGate, EventBus, Session, SessionSetup, ToolExecutor, TurnEnd};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{CodeError, Effort, Event, ModelId, PermissionRules, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Finds the same errors each time, and keeps what it was asked.
struct Finds {
    errors: Vec<CodeError>,
    asked: Mutex<Vec<Vec<PathBuf>>>,
    opened: Mutex<Vec<PathBuf>>,
    /// Never answers.
    hangs: bool,
}

impl Finds {
    fn new(errors: Vec<CodeError>) -> Self {
        Self {
            errors,
            asked: Mutex::default(),
            opened: Mutex::default(),
            hangs: false,
        }
    }

    fn asked(&self) -> Vec<Vec<PathBuf>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl CodeChecks for Finds {
    fn opened(&self, file: &Path) {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(file.to_path_buf());
    }

    fn touched(&self, _files: Vec<PathBuf>) {}

    fn check<'a>(&'a self, changed: &'a [PathBuf]) -> Checking<'a> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(changed.to_vec());
        Box::pin(async move {
            if self.hangs {
                std::future::pending::<()>().await;
            }
            self.errors.clone()
        })
    }
}

/// Says "done" to every call, or fails every one.
struct Tools {
    fail: bool,
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        if self.fail {
            return ToolResult::Error {
                message: "no".to_owned(),
            };
        }
        ToolResult::Ok { output: json!("done") }
    }
}

fn setup(bus: EventBus) -> SessionSetup {
    SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    }
}

fn error(line: u32, message: &str) -> CodeError {
    CodeError {
        path: "a.rs".to_owned(),
        line,
        column: 5,
        message: message.to_owned(),
    }
}

fn call(name: &str, path: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input: json!({ "path": path }),
    }
}

/// Runs one turn and gives back the session, every event of it, and what its last request held.
async fn turn(checks: &Arc<Finds>, fail: bool, calls: Vec<FakeTurn>) -> (Session, Vec<Event>, Vec<Message>) {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = Session::start(setup(bus));
    session.set_code_checks(Some(Arc::clone(checks) as Arc<dyn CodeChecks>));
    let provider = FakeProvider::new(calls);
    let end = session
        .run_turn("go", &provider, &Tools { fail }, &DenyAllGate, CancellationToken::new())
        .await;
    assert!(matches!(end, TurnEnd::Done(_)), "{end:?}");
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(event);
    }
    let last = provider.requests().pop().map(|request| request.messages);
    (session, seen, last.unwrap_or_default())
}

fn result_text(messages: &[Message]) -> String {
    let results = messages.iter().filter_map(|message| match message {
        Message::Tool {
            result: ToolResult::Ok { output },
            ..
        } => output.as_str(),
        _ => None,
    });
    results.collect::<Vec<_>>().join("|")
}

fn done() -> FakeTurn {
    FakeTurn::Text(vec!["done".to_owned()])
}

#[tokio::test]
async fn the_model_reads_the_errors_with_the_result_of_its_edit() {
    let checks = Arc::new(Finds::new(vec![error(3, "mismatched types")]));
    let (_, events, read) = turn(&checks, false, vec![call("edit", "a.rs"), done()]).await;
    let text = result_text(&read);
    assert!(
        text.starts_with("done\n\n") && text.ends_with("\na.rs:3:5: mismatched types"),
        "{text}"
    );
    assert_eq!(checks.asked().len(), 1);
    let resumed = Session::resume(setup(EventBus::default()), &events);
    assert_eq!(result_text(&resumed.messages), text, "a resumed session knows them too");
}

#[tokio::test]
async fn nothing_is_checked_without_a_change() {
    let checks = Arc::new(Finds::new(vec![error(3, "x")]));
    turn(&checks, false, vec![call("read", "a.rs"), done()]).await;
    assert!(checks.asked().is_empty());
    let opened = checks.opened.lock().map(|opened| opened.len());
    assert_eq!(opened.ok(), Some(1), "but whoever checks can get ready");
    turn(&checks, true, vec![call("edit", "a.rs"), done()]).await;
    assert!(checks.asked().is_empty(), "a failed edit changed nothing");
}

#[tokio::test]
async fn clean_code_adds_nothing() {
    let checks = Arc::new(Finds::new(Vec::new()));
    let (_, events, read) = turn(&checks, false, vec![call("write", "a.rs"), done()]).await;
    assert_eq!(result_text(&read), "done");
    assert!(!events.iter().any(|event| matches!(event, Event::CodeErrors { .. })));
}

#[tokio::test]
async fn many_and_long_errors_are_cut_and_counted() {
    let long = "é".repeat(3_000);
    let checks = Arc::new(Finds::new((1..=25).map(|line| error(line, &long)).collect()));
    let (_, events, read) = turn(&checks, false, vec![call("edit", "a.rs"), done()]).await;
    assert!(result_text(&read).ends_with("…\nand 5 more"));
    let kept = events.iter().find_map(|event| match event {
        Event::CodeErrors { errors, more, .. } => Some((errors.len(), *more, errors[0].message.chars().count())),
        _ => None,
    });
    assert_eq!(kept, Some((20, 5, 1_001)));
}

#[tokio::test]
async fn a_stop_does_not_wait_for_the_check() {
    let checks = Arc::new(Finds {
        hangs: true,
        ..Finds::new(Vec::new())
    });
    let bus = EventBus::default();
    let mut session = Session::start(setup(bus));
    session.set_code_checks(Some(Arc::clone(&checks) as Arc<dyn CodeChecks>));
    let provider = FakeProvider::new(vec![call("edit", "a.rs"), done()]);
    let cancel = CancellationToken::new();
    let stop = async {
        while checks.asked().is_empty() {
            tokio::task::yield_now().await;
        }
        cancel.cancel();
    };
    let tools = Tools { fail: false };
    let run = session.run_turn("go", &provider, &tools, &DenyAllGate, cancel.clone());
    let (end, ()) = tokio::join!(run, stop);
    assert_eq!(end, TurnEnd::Stopped);
}
