//! Plan 17 core guarantees: parallel read-only tool batches, loop detection, and proactive pre-compaction.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ez_core::{
    AllowTrustedGate, ApprovalGate, CallPlace, Connecting, EventBus, ModelSource, Session, SessionSetup, ToolExecutor,
    TurnEnd,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{AnyProvider, Limits, Provider, Request, ToolSpec};
use ez_protocol::{
    ApprovalReply, Event, ModelId, ModelRoutes, PermissionMode, PermissionRules, Question, TokenUsage, ToolResult,
};
use futures_core::Stream;
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context as TaskContext, Poll};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

struct BatchStream(std::vec::IntoIter<Event>);

impl Stream for BatchStream {
    type Item = Event;
    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.0.next())
    }
}

struct MultiCallProvider(Mutex<std::vec::IntoIter<Vec<Event>>>);

impl Provider for MultiCallProvider {
    fn stream(&self, _request: Request) -> impl Stream<Item = Event> + Send {
        let events = self.0.lock().ok().and_then(|mut q| q.next()).unwrap_or_default();
        BatchStream(events.into_iter())
    }
}

struct SlowReadTools {
    in_flight: AtomicUsize,
    peak: AtomicUsize,
}

impl SlowReadTools {
    fn new() -> Self {
        Self {
            in_flight: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }
}

impl ToolExecutor for SlowReadTools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    fn is_parallel_safe(&self, name: &str, _input: &Value) -> bool {
        name == "read"
    }

    async fn execute(&self, name: &str, input: Value, _place: CallPlace) -> ToolResult {
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        let delay = input.get("ms").and_then(Value::as_u64).unwrap_or(60);
        tokio::time::sleep(Duration::from_millis(delay)).await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        ToolResult::Ok {
            output: json!(format!(
                "{name}:{}",
                input.get("path").and_then(Value::as_str).unwrap_or("")
            )),
        }
    }
}

struct InteractiveContinueGate {
    asked: AtomicUsize,
}

impl ApprovalGate for InteractiveContinueGate {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        self.asked.fetch_add(1, Ordering::SeqCst);
        ApprovalReply::Deny
    }
}

struct BoundedModel {
    script: FakeProvider,
    compact_at: Option<u64>,
}

impl Provider for BoundedModel {
    fn stream(&self, request: Request) -> impl Stream<Item = Event> + Send {
        self.script.stream(request)
    }

    fn limits(&self) -> Limits {
        Limits {
            compact_at: self.compact_at,
            ..Limits::default()
        }
    }
}

struct SummarySource {
    provider: Arc<dyn AnyProvider>,
    calls: Arc<AtomicUsize>,
}

impl ModelSource for SummarySource {
    fn connect<'a>(&'a self, _model: &'a ModelId) -> Connecting<'a> {
        let provider = Arc::clone(&self.provider);
        let calls = Arc::clone(&self.calls);
        Box::pin(async move {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(provider)
        })
    }
}

fn open() -> (Session, UnboundedReceiver<Event>) {
    let bus = EventBus::default();
    let events = bus.subscribe();
    let setup = SessionSetup {
        id: "s-plan17".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode: PermissionMode::Bypass,
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    };
    (Session::start(setup), events)
}

#[tokio::test]
async fn consecutive_read_only_tools_run_in_parallel_and_commit_in_order() {
    let (mut session, mut events) = open();
    let tools = SlowReadTools::new();
    let call = |id: &str, path: &str, ms: u64| Event::ToolCall {
        session_id: "s-plan17".to_owned(),
        call_id: id.to_owned(),
        name: "read".to_owned(),
        input: json!({ "path": path, "ms": ms }),
    };
    let done = |mid: &str| Event::MessageDone {
        session_id: "s-plan17".to_owned(),
        message_id: mid.to_owned(),
        model: None,
        truncated: false,
        usage: TokenUsage {
            input_tokens: 1,
            output_tokens: 1,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
    };
    let model = MultiCallProvider(Mutex::new(
        vec![
            vec![
                call("c1", "a.rs", 90),
                call("c2", "b.rs", 30),
                call("c3", "c.rs", 60),
                done("m-1"),
            ],
            vec![
                Event::MessageDelta {
                    session_id: "s-plan17".to_owned(),
                    message_id: "m-2".to_owned(),
                    text: "done".to_owned(),
                },
                done("m-2"),
            ],
        ]
        .into_iter(),
    ));
    let end = session
        .run_turn(
            "read three",
            &model,
            &tools,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(end, TurnEnd::Done("done".to_owned()));
    assert!(tools.peak.load(Ordering::SeqCst) >= 2, "calls should overlap");
    let order: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::ToolResultEvent { call_id, .. } => Some(call_id),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec!["c1", "c2", "c3"]);
}

#[tokio::test]
async fn repeating_tool_calls_nudge_then_pause_for_user() {
    let (mut session, mut events) = open();
    let tools = SlowReadTools::new();
    let same_call = || FakeTurn::Tool {
        name: "read".to_owned(),
        input: json!({ "path": "same.rs", "ms": 1 }),
    };
    let model = FakeProvider::new(vec![
        same_call(),
        same_call(),
        same_call(),
        same_call(),
        same_call(),
        FakeTurn::Text(vec!["unreachable".to_owned()]),
    ]);
    let gate = InteractiveContinueGate {
        asked: AtomicUsize::new(0),
    };
    let end = session
        .run_turn("stuck", &model, &tools, &gate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Stopped);
    assert_eq!(gate.asked.load(Ordering::SeqCst), 1);
    let results: Vec<(String, String)> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::ToolResultEvent {
                call_id,
                result: ToolResult::Ok { output },
                ..
            } => Some((call_id, output.as_str().unwrap_or_default().to_owned())),
            _ => None,
        })
        .collect();
    assert!(!results[0].1.contains("[note:"));
    assert!(results[2].1.contains("3 times"), "{}", results[2].1);
}

#[tokio::test]
async fn proactive_background_compaction_swaps_cached_summary() {
    let (mut session, mut events) = open();
    let bg_calls = Arc::new(AtomicUsize::new(0));
    let bg_provider = Arc::new(BoundedModel {
        script: FakeProvider::new(vec![FakeTurn::Text(vec!["prewarmed summary".to_owned()])]),
        compact_at: Some(20_000),
    });
    session.set_routes(
        ModelRoutes::default(),
        Arc::new(SummarySource {
            provider: bg_provider,
            calls: Arc::clone(&bg_calls),
        }),
    );
    let tools = SlowReadTools::new();
    // Turn 1 builds history to ~80% of compact_at (1000 tokens -> ~800 tokens), triggering pre-compaction.
    let model = BoundedModel {
        script: FakeProvider::new(vec![
            FakeTurn::Text(vec!["word ".to_owned(); 820]),
            FakeTurn::Text(vec!["final answer".to_owned()]),
        ]),
        compact_at: Some(1_000),
    };
    let end1 = session
        .run_turn(
            "start work",
            &model,
            &tools,
            &AllowTrustedGate,
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(end1, TurnEnd::Done(_)));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        bg_calls.load(Ordering::SeqCst),
        1,
        "background summary should have started"
    );

    // Turn 2 crosses compact_at (1000 tokens) and consumes the prewarmed summary without asking the main model to summarize.
    let big_user = "more ".repeat(400);
    let end2 = session
        .run_turn(&big_user, &model, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end2, TurnEnd::Done("final answer".to_owned()));
    let compacted = std::iter::from_fn(|| events.try_recv().ok()).find_map(|event| match event {
        Event::SessionCompacted { summary, .. } => Some(summary),
        _ => None,
    });
    assert_eq!(compacted.as_deref(), Some("prewarmed summary"));
}
