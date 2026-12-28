//! How the turn loop waits for and bounds another try after a provider refuses.

use std::time::Duration;

use ez_core::{AllowTrustedGate, CallPlace, EventBus, Session, SessionSetup, ToolExecutor, TurnEnd};
use ez_models::ToolSpec;
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_protocol::{Event, ModelId, PermissionRules, ToolResult};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

struct NoTools;

impl ToolExecutor for NoTools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok { output: json!(null) }
    }
}

fn open() -> (Session, UnboundedReceiver<Event>, NoTools) {
    let bus = EventBus::default();
    let events = bus.subscribe();
    let setup = SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules::default(),
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    };
    (Session::start(setup), events, NoTools)
}

fn drain(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

fn text(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

fn busy() -> FakeTurn {
    FakeTurn::Error {
        message: "busy".to_owned(),
        retryable: true,
    }
}

#[tokio::test(start_paused = true)]
async fn a_provider_retry_hint_sets_the_wait() {
    let (mut session, mut events, tools) = open();
    let provider = FakeProvider::new(vec![
        FakeTurn::RetryAfter {
            message: "busy".to_owned(),
            retry_after_ms: 250,
        },
        text("made it"),
    ]);
    let start = tokio::time::Instant::now();
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Done("made it".to_owned()));
    assert_eq!(start.elapsed(), Duration::from_millis(250));
    let waits: Vec<u64> = drain(&mut events)
        .iter()
        .filter_map(|event| match event {
            Event::SessionRetrying { wait_ms, .. } => Some(*wait_ms),
            _ => None,
        })
        .collect();
    assert_eq!(waits, [250]);
}

#[tokio::test(start_paused = true)]
async fn a_permanent_limit_is_not_retried() {
    let (mut session, mut events, tools) = open();
    let provider = FakeProvider::new(vec![
        FakeTurn::Error {
            message: "Free usage limit reached".to_owned(),
            retryable: false,
        },
        text("never asked"),
    ]);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Failed("Free usage limit reached".to_owned()));
    assert_eq!(provider.requests().len(), 1);
    let seen = drain(&mut events);
    assert!(!seen.iter().any(|event| matches!(event, Event::SessionRetrying { .. })));
    let errors: Vec<(&str, bool, Option<u64>)> = seen
        .iter()
        .filter_map(|event| match event {
            Event::SessionError {
                message,
                retryable,
                retry_after_ms,
                ..
            } => Some((message.as_str(), *retryable, *retry_after_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(errors, [("Free usage limit reached", false, None)]);
}

#[tokio::test(start_paused = true)]
async fn a_transient_failure_is_retried_only_three_times() {
    let (mut session, mut events, tools) = open();
    let mut script = vec![busy(); 5];
    script.push(text("never asked"));
    let provider = FakeProvider::new(script);
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Failed("busy".to_owned()));
    assert_eq!(provider.requests().len(), 4);
    let seen = drain(&mut events);
    let attempts: Vec<u32> = seen
        .iter()
        .filter_map(|event| match event {
            Event::SessionRetrying { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(attempts, [1, 2, 3]);
    let errors = seen
        .iter()
        .filter(|event| matches!(event, Event::SessionError { .. }))
        .count();
    assert_eq!(errors, 1);
}

#[tokio::test(start_paused = true)]
async fn a_wait_ends_when_a_try_is_wanted_now() {
    let (mut session, mut events, tools) = open();
    let provider = FakeProvider::new(vec![
        FakeTurn::RetryAfter {
            message: "busy".to_owned(),
            retry_after_ms: 60_000,
        },
        text("made it"),
    ]);
    let controls = session.controls();
    // Nobody waits yet, so this is not kept for later.
    controls.try_now();
    let watch = async {
        while let Some(event) = events.recv().await {
            if matches!(event, Event::SessionRetrying { .. }) {
                tokio::time::sleep(Duration::from_secs(2)).await;
                controls.try_now();
                return;
            }
        }
    };
    let start = tokio::time::Instant::now();
    let (end, ()) = tokio::join!(
        session.run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new()),
        watch
    );
    assert_eq!(end, TurnEnd::Done("made it".to_owned()));
    assert_eq!(start.elapsed(), Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn stopping_cancels_a_retry_wait() {
    let (mut session, mut events, tools) = open();
    let provider = FakeProvider::new(vec![
        FakeTurn::RetryAfter {
            message: "busy".to_owned(),
            retry_after_ms: 60_000,
        },
        text("never asked"),
    ]);
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let watch = async {
        while let Some(event) = events.recv().await {
            if matches!(event, Event::SessionRetrying { .. }) {
                stop.cancel();
                return;
            }
        }
    };
    let (end, ()) = tokio::join!(
        session.run_turn("go", &provider, &tools, &AllowTrustedGate, cancel),
        watch
    );
    assert_eq!(end, TurnEnd::Stopped);
    assert_eq!(provider.requests().len(), 1);
    let seen = drain(&mut events);
    assert!(seen.iter().any(|event| matches!(event, Event::TurnStopped { .. })));
}

#[tokio::test(start_paused = true)]
async fn a_hint_is_carried_to_the_final_error_when_retries_run_out() {
    let (mut session, mut events, tools) = open();
    let provider = FakeProvider::new(
        (0..4)
            .map(|_| FakeTurn::RetryAfter {
                message: "busy".to_owned(),
                retry_after_ms: 5_000,
            })
            .collect(),
    );
    let end = session
        .run_turn("go", &provider, &tools, &AllowTrustedGate, CancellationToken::new())
        .await;
    assert_eq!(end, TurnEnd::Failed("busy".to_owned()));
    let seen = drain(&mut events);
    assert!(seen.iter().any(|event| matches!(
        event,
        Event::SessionError {
            retry_after_ms: Some(5_000),
            ..
        }
    )));
}
