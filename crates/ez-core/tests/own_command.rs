//! A command the user runs is part of the conversation, and a deny rule still holds.

use ez_core::history::messages_from_events;
use ez_core::{CallPlace, EventBus, PermissionRules, Session, SessionSetup, ToolExecutor};
use ez_models::{Message, ToolSpec};
use ez_protocol::{Event, ModelId, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Prints the command it was given.
struct Echo;

impl ToolExecutor for Echo {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, input: Value, _place: CallPlace) -> ToolResult {
        ToolResult::Ok {
            output: input.get("command").cloned().unwrap_or_default(),
        }
    }
}

async fn run(command: &str) -> (Session, Vec<Event>) {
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
            deny: vec!["rm *".to_owned()],
            ..PermissionRules::default()
        },
        effort: ez_protocol::Effort::Medium,
        system_prompt: String::new(),
        bus,
        log: None,
    });
    session.run_command(command, &Echo, CancellationToken::new()).await;
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(event);
    }
    (session, seen)
}

fn result(session: &Session) -> Option<&ToolResult> {
    match session.messages.last() {
        Some(Message::Tool { result, .. }) => Some(result),
        _ => None,
    }
}

#[tokio::test]
async fn it_runs_without_a_question_and_the_model_sees_it() {
    let (session, events) = run("npm test").await;
    let asked = Message::User {
        text: "! npm test".to_owned(),
    };
    assert_eq!(session.messages.first(), Some(&asked));
    assert_eq!(
        result(&session),
        Some(&ToolResult::Ok {
            output: json!("npm test")
        })
    );
    assert_eq!(messages_from_events(&events), session.messages);
}

#[tokio::test]
async fn a_deny_rule_still_holds() {
    let (session, _) = run("ls; rm -rf /").await;
    assert!(matches!(result(&session), Some(ToolResult::Error { .. })));
}
