//! A tool called through `use_tool` is that tool for the rules, the user, the screen and the one who runs it.

use std::sync::{Mutex, PoisonError};

use ez_core::{ApprovalGate, CallPlace, EventBus, Session, SessionSetup, ToolExecutor};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{ApprovalReply, Effort, Event, ModelId, PermissionMode, PermissionRules, Question, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Keeps what ran.
#[derive(Default)]
struct Tools(Mutex<Vec<(String, Value)>>);

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, name: &str, input: Value, _place: CallPlace) -> ToolResult {
        let mut ran = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        ran.push((name.to_owned(), input));
        ToolResult::Ok { output: json!("ran") }
    }
}

/// Says yes, and keeps what it was asked.
#[derive(Default)]
struct Yes(Mutex<Vec<Question>>);

impl ApprovalGate for Yes {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(question.clone());
        ApprovalReply::AllowOnce
    }
}

struct Outcome {
    ran: Vec<(String, Value)>,
    asked: Vec<String>,
    shown: Vec<String>,
    kept: Vec<String>,
}

async fn call(mode: PermissionMode, deny: &str, name: &str, arguments: Value) -> Outcome {
    let bus = EventBus::default();
    let mut events = bus.subscribe();
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode,
            deny: vec![deny.to_owned()],
            ..PermissionRules::default()
        },
        effort: Effort::Medium,
        system_prompt: "Be brief.".to_owned(),
        bus,
        log: None,
    });
    let through = FakeTurn::Tool {
        name: "use_tool".to_owned(),
        input: json!({ "name": name, "arguments": arguments }),
    };
    let provider = FakeProvider::new(vec![through, FakeTurn::Text(vec!["done".to_owned()])]);
    let (tools, gate) = (Tools::default(), Yes::default());
    session
        .run_turn("go", &provider, &tools, &gate, CancellationToken::new())
        .await;
    let mut shown = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::ToolCall { name, .. } = event {
            shown.push(name);
        }
    }
    let kept = session.messages.iter().filter_map(|message| match message {
        Message::Model { calls, .. } => calls.first().map(|call| call.name.clone()),
        _ => None,
    });
    let asked = gate.0.into_inner().unwrap_or_else(PoisonError::into_inner);
    Outcome {
        kept: kept.collect(),
        ran: tools.0.into_inner().unwrap_or_else(PoisonError::into_inner),
        asked: asked.into_iter().map(|question| question.target).collect(),
        shown,
    }
}

#[tokio::test]
async fn the_user_is_asked_about_the_tool_inside_and_it_runs() {
    let end = call(PermissionMode::Build, "x", "lab__echo", json!({ "a": 1 })).await;
    assert_eq!(end.asked, ["lab__echo"]);
    assert_eq!(end.ran, [("lab__echo".to_owned(), json!({ "a": 1 }))]);
    assert_eq!(end.shown, ["lab__echo"]);
    // The model has to find its own words in the conversation, or the provider's cache starts over.
    assert_eq!(end.kept, ["use_tool"]);
}

#[tokio::test]
async fn a_deny_rule_holds_for_the_tool_inside() {
    let end = call(PermissionMode::Bypass, "lab__*", "lab__echo", json!({})).await;
    assert!(end.ran.is_empty(), "{:?}", end.ran);
    let end = call(PermissionMode::Bypass, "rm *", "shell", json!({ "command": "rm x" })).await;
    assert!(end.ran.is_empty(), "{:?}", end.ran);
}
