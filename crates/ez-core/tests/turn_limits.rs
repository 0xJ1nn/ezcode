//! How long a turn goes on, and the tools a model is offered.

use std::sync::Mutex;

use ez_core::{AllowTrustedGate, CallPlace, EventBus, PermissionRules, Session, SessionSetup, ToolExecutor, TurnEnd};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Limits, Provider, Request, ToolSpec};
use ez_protocol::{Effort, Event, ModelId, ToolResult};
use futures_core::Stream;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Runs any call and records its name.
struct Tools {
    ran: Mutex<Vec<String>>,
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "read".to_owned(),
            description: "Reads a file".to_owned(),
            input_schema: json!({ "type": "object" }),
        }]
    }

    async fn execute(&self, name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        if let Ok(mut ran) = self.ran.lock() {
            ran.push(name.to_owned());
        }
        ToolResult::Ok { output: json!("ok") }
    }
}

fn session() -> (Session, Tools) {
    let bus = EventBus::default();
    let setup = SessionSetup {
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
    };
    (
        Session::start(setup),
        Tools {
            ran: Mutex::new(Vec::new()),
        },
    )
}

fn tool(name: &str) -> FakeTurn {
    FakeTurn::Tool {
        name: name.to_owned(),
        input: json!({}),
    }
}

fn text(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

/// A provider that reports its model cannot call tools, around the fake one.
struct NoTools(FakeProvider);

impl Provider for NoTools {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        self.0.stream(request)
    }

    fn limits(&self) -> Limits {
        Limits {
            supports_tools: Some(false),
            ..Limits::default()
        }
    }
}

#[tokio::test]
async fn a_turn_goes_on_until_the_model_has_finished() {
    let (mut session, tools) = session();
    let mut script = vec![tool("read"); 300];
    script.push(text("done"));
    let provider = FakeProvider::new(script);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    assert_eq!(provider.requests().len(), 301);
}

#[tokio::test]
async fn a_model_that_cannot_call_tools_is_sent_none() {
    let (mut session, tools) = session();
    let with_tools = FakeProvider::new(vec![text("hi")]);
    let end = session
        .run_turn("go", &with_tools, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("hi".to_owned()));
    assert_eq!(with_tools.requests()[0].tools.len(), 1);

    let without = NoTools(FakeProvider::new(vec![text("hi")]));
    let end = session
        .run_turn("go", &without, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("hi".to_owned()));
    assert!(without.0.requests()[0].tools.is_empty());
}
