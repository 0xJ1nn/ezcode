//! After a web page is read, a standing rule no longer speaks for the user until their next message.

use std::sync::Mutex;

use ez_core::{ApprovalGate, CallPlace, EventBus, Session, SessionSetup, ToolExecutor};
use ez_models::ToolSpec;
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_protocol::{ApprovalReply, ModelId, PermissionRules, Question, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Tools;

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!("ran") }
    }
}

/// Says yes, and keeps what it was asked.
#[derive(Default)]
struct Yes(Mutex<Vec<(String, bool)>>);

impl ApprovalGate for Yes {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        if let Ok(mut asked) = self.0.lock() {
            asked.push((question.target.clone(), question.untrusted));
        }
        ApprovalReply::AllowOnce
    }
}

fn call(name: &str, input: Value) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input,
    }
}

#[tokio::test]
async fn a_page_ends_what_the_rules_allow_until_the_next_message() {
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            sandbox: false,
            allow: vec!["npm *".to_owned(), "https://docs.rs/*".to_owned()],
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: None,
    });
    let test = || call("shell", json!({ "command": "npm test" }));
    let provider = FakeProvider::new(vec![
        test(),
        call("web", json!({ "action": "fetch", "url": "https://docs.rs/serde" })),
        test(),
        call("read", json!({ "path": "a.txt" })),
        call("edit", json!({ "path": "a.txt", "edits": [] })),
        FakeTurn::Text(vec!["done".to_owned()]),
        test(),
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    let gate = Yes::default();
    for prompt in ["read the page", "test again"] {
        session
            .run_turn(prompt, &provider, &Tools, &gate, CancellationToken::new())
            .await;
    }
    let asked = gate.0.into_inner().unwrap_or_default();
    assert_eq!(asked, [("npm test".to_owned(), true)]);
}

struct FailedWeb;

impl ToolExecutor for FailedWeb {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        if name == "web" {
            ToolResult::Error {
                message: "the site failed".to_owned(),
            }
        } else {
            ToolResult::Ok { output: json!("ran") }
        }
    }
}

#[tokio::test]
async fn a_failed_web_call_still_ends_what_the_rules_allow() {
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            sandbox: false,
            allow: vec!["npm *".to_owned(), "https://docs.rs/*".to_owned()],
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: None,
    });
    let provider = FakeProvider::new(vec![
        call("web", json!({ "action": "fetch", "url": "https://docs.rs/serde" })),
        call("shell", json!({ "command": "npm test" })),
        FakeTurn::Text(vec!["done".to_owned()]),
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    let gate = Yes::default();
    session
        .run_turn("read the page", &provider, &FailedWeb, &gate, CancellationToken::new())
        .await;
    let asked = gate.0.into_inner().unwrap_or_default();
    assert_eq!(asked, [("npm test".to_owned(), true)]);
}

#[tokio::test]
async fn what_an_outside_tool_says_ends_what_the_rules_allow() {
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            sandbox: false,
            allow: vec!["npm *".to_owned(), "linear__*".to_owned()],
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: None,
    });
    let provider = FakeProvider::new(vec![
        call("linear__list_issues", json!({})),
        call("shell", json!({ "command": "npm test" })),
        FakeTurn::Text(vec!["done".to_owned()]),
    ]);
    let gate = Yes::default();
    session
        .run_turn("look", &provider, &Tools, &gate, CancellationToken::new())
        .await;
    let asked = gate.0.into_inner().unwrap_or_default();
    assert_eq!(asked, [("npm test".to_owned(), true)]);
}
