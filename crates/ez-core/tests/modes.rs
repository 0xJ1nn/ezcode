//! What each mode does by itself, asks, or has checked.

use std::path::Path;
use std::sync::Mutex;

use ez_core::{
    ApprovalGate, CallCheck, CallPlace, Decision, EventBus, Session, SessionSetup, ToolExecutor, check_permission,
    question,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{ApprovalReply, Effort, ModelId, PermissionMode, PermissionRules, Question, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The decision in one word: run, fenced, ask or check.
fn decide(mode: PermissionMode, sandbox: bool, name: &str, input: &Value) -> &'static str {
    let rules = PermissionRules {
        mode,
        ..PermissionRules::default()
    };
    let call = CallCheck {
        name,
        input,
        cwd: Path::new("/work"),
        untrusted: false,
        sandbox,
    };
    match check_permission(&rules, call) {
        Decision::Allow => "run",
        Decision::Fenced => "fenced",
        Decision::Ask(_) => "ask",
        Decision::Check(_) => "check",
        Decision::Deny { .. } => "deny",
    }
}

#[test]
fn each_mode_does_what_its_name_says() {
    let calls = [
        ("shell", json!({ "command": "npm test" })),
        (
            "shell",
            json!({ "command": "npm install", "outside": "needs the network" }),
        ),
        ("git", json!({ "action": "commit", "message": "x" })),
        ("edit", json!({ "path": "src/lib.rs" })),
        ("write", json!({ "path": ".git/hooks/pre-commit" })),
        ("read", json!({ "path": ".env" })),
        ("web", json!({ "url": "https://docs.rs/serde" })),
        ("read", json!({ "path": "src/lib.rs" })),
    ];
    let row = |mode, sandbox| calls.clone().map(|(name, input)| decide(mode, sandbox, name, &input));
    let (ask, build) = (PermissionMode::Ask, PermissionMode::Build);
    let (auto, bypass) = (PermissionMode::Auto, PermissionMode::Bypass);
    assert_eq!(row(ask, true), ["ask", "ask", "ask", "ask", "ask", "ask", "ask", "run"]);
    assert_eq!(
        row(build, true),
        ["fenced", "ask", "fenced", "run", "ask", "ask", "ask", "run"]
    );
    assert_eq!(
        row(build, false),
        ["ask", "ask", "ask", "run", "ask", "ask", "ask", "run"]
    );
    assert_eq!(
        row(auto, true),
        ["fenced", "check", "fenced", "run", "check", "check", "run", "run"]
    );
    assert_eq!(
        row(auto, false),
        ["check", "check", "check", "run", "check", "check", "run", "run"]
    );
    assert_eq!(row(bypass, true), ["run"; 8]);
}

#[test]
fn a_question_to_leave_the_sandbox_says_why() {
    let input = json!({ "command": "npm install", "outside": "needs the network" });
    let question = question("shell", "npm install", &input, false);
    assert_eq!(question.verb, "run outside the sandbox");
    assert_eq!(question.detail, ["because: needs the network"]);
}

/// Keeps whether each call ran in the sandbox.
#[derive(Default)]
struct Tools(Mutex<Vec<bool>>);

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, place: CallPlace) -> ToolResult {
        if let Ok(mut ran) = self.0.lock() {
            ran.push(place.fenced);
        }
        ToolResult::Ok { output: json!("ran") }
    }
}

/// Fails the test when anybody is asked.
struct Nobody;

impl ApprovalGate for Nobody {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        assert!(question.target.is_empty(), "asked about {}", question.target);
        ApprovalReply::Deny
    }
}

fn session(mode: PermissionMode) -> Session {
    with_rules(PermissionRules {
        mode,
        ..PermissionRules::default()
    })
}

fn with_rules(rules: PermissionRules) -> Session {
    Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules,
        effort: Effort::Medium,
        system_prompt: String::new(),
        bus: EventBus::default(),
        log: None,
    })
}

fn leaving() -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": "npm install", "outside": "needs the network" }),
    }
}

fn says(text: &str) -> FakeTurn {
    FakeTurn::Text(vec![text.to_owned()])
}

#[tokio::test]
async fn auto_asks_the_model_and_never_the_user() {
    for (answer, runs) in [("YES", 1), ("NO: not asked for", 0), ("", 0)] {
        let mut session = session(PermissionMode::Auto);
        let provider = FakeProvider::new(vec![leaving(), says(answer), says("done")]);
        let tools = Tools::default();
        session
            .run_turn("add left-pad", &provider, &tools, &Nobody, CancellationToken::new())
            .await;
        let ran = tools.0.into_inner().unwrap_or_default();
        assert_eq!(ran, vec![false; runs], "{answer}");
        let asked = provider.requests();
        assert_eq!(asked.len(), 3);
        let seen = format!("{:?}", asked[1].messages);
        assert!(seen.contains("add left-pad") && seen.contains("npm install"), "{seen}");
        assert!(asked[1].tools.is_empty(), "the check cannot act");
        // The check leaves no trace in the conversation but its answer to the call.
        assert_eq!(session.messages.len(), 4);
        let told = matches!(&session.messages[2], Message::Tool { result: ToolResult::Error { message }, .. } if message.contains("Auto mode"));
        assert_eq!(told, runs == 0);
    }
}

/// Changes the mode instead of answering, as the user can while a question is open.
struct ModeChange(ez_core::Controls, PermissionMode);

impl ApprovalGate for ModeChange {
    async fn approve(&self, _question: &Question) -> ApprovalReply {
        self.0.set_mode(self.1);
        ApprovalReply::Recheck
    }
}

#[tokio::test]
async fn an_open_question_follows_a_change_of_mode() {
    let mut session = session(PermissionMode::Ask);
    let gate = ModeChange(session.controls(), PermissionMode::Bypass);
    let provider = FakeProvider::new(vec![leaving(), says("done")]);
    let tools = Tools::default();
    session
        .run_turn("add left-pad", &provider, &tools, &gate, CancellationToken::new())
        .await;
    assert_eq!(tools.0.into_inner().unwrap_or_default(), [false]);
}

/// A command that wants to reach a site, twice.
struct Reaches(Mutex<Vec<bool>>);

impl ToolExecutor for Reaches {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, place: CallPlace) -> ToolResult {
        for _ in 0..2 {
            let allowed = place.sites.ask("registry.npmjs.org".to_owned()).await;
            if let Ok(mut answers) = self.0.lock() {
                answers.push(allowed);
            }
        }
        ToolResult::Ok { output: json!("ran") }
    }
}

/// Says "always", and keeps what it was asked.
#[derive(Default)]
struct Always(Mutex<Vec<String>>);

impl ApprovalGate for Always {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        if let Ok(mut asked) = self.0.lock() {
            asked.push(format!(
                "{} {} {}",
                question.verb,
                question.target,
                question.detail.join(" ")
            ));
        }
        ApprovalReply::AllowAlways
    }
}

fn installing() -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": "npm install" }),
    }
}

#[tokio::test]
async fn a_running_command_asks_about_a_site_and_the_answer_reaches_it() {
    if !ez_sandbox::is_available() {
        return;
    }
    let mut session = session(PermissionMode::Build);
    let (tools, gate) = (Reaches(Mutex::default()), Always::default());
    let provider = FakeProvider::new(vec![installing(), says("done")]);
    session
        .run_turn("install", &provider, &tools, &gate, CancellationToken::new())
        .await;
    assert_eq!(tools.0.into_inner().unwrap_or_default(), [true, true]);
    let asked = gate.0.into_inner().unwrap_or_default();
    assert_eq!(
        asked,
        ["reach registry.npmjs.org from: npm install"],
        "always holds for the turn"
    );
}

#[tokio::test]
async fn rules_answer_for_a_site_and_auto_has_it_checked() {
    if !ez_sandbox::is_available() {
        return;
    }
    for (allow, deny, answer, reached) in [
        (vec!["https://registry.npmjs.org/*"], vec![], None, true),
        (vec!["https://registry.npmjs.org/react"], vec![], Some("NO"), false),
        (vec![], vec!["https://*.npmjs.org/*"], None, false),
        (vec![], vec![], Some("YES"), true),
    ] {
        let list = |rules: Vec<&str>| rules.into_iter().map(str::to_owned).collect();
        let mut session = with_rules(PermissionRules {
            mode: PermissionMode::Auto,
            allow: list(allow),
            deny: list(deny),
            ..PermissionRules::default()
        });
        let mut script = vec![installing()];
        script.extend(answer.into_iter().flat_map(|answer| [says(answer), says(answer)]));
        script.push(says("done"));
        let tools = Reaches(Mutex::default());
        let provider = FakeProvider::new(script);
        session
            .run_turn("install", &provider, &tools, &Nobody, CancellationToken::new())
            .await;
        assert_eq!(tools.0.into_inner().unwrap_or_default(), [reached; 2], "{answer:?}");
    }
}
