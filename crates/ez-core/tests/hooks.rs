//! What hooks can do to a turn: refuse, ask, add, keep it going and end it, and what they cannot.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{
    ApprovalGate, CallPlace, EventBus, Hearing, HookRunner, Moment, Scene, Session, SessionSetup, ToolExecutor,
    TurnEnd, Word,
};
use ez_models::fake::{FakeProvider, FakeTurn};
use ez_models::{Message, ToolSpec};
use ez_protocol::{ApprovalReply, Effort, ModelId, PermissionMode, PermissionRules, Question, ToolResult};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Answers with its words one after the other, then lets everything go on. Keeps what it heard.
#[derive(Default)]
struct Script {
    words: Mutex<VecDeque<Word>>,
    heard: Mutex<Vec<String>>,
}

impl Script {
    fn new(words: impl IntoIterator<Item = Word>) -> Arc<Self> {
        Arc::new(Self {
            words: Mutex::new(words.into_iter().collect()),
            heard: Mutex::default(),
        })
    }

    fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl HookRunner for Script {
    fn run<'a>(&'a self, _scene: Scene<'a>, moment: Moment<'a>) -> Hearing<'a> {
        let heard = match moment {
            Moment::SessionStart { again } => format!("start {again}"),
            Moment::BeforeTool(call) => format!("before {}", call.name),
            Moment::AfterTool(call, output) => format!("after {} {output}", call.name),
            Moment::Stop { again, said } => format!("stop {again} {said}"),
        };
        self.heard.lock().unwrap_or_else(PoisonError::into_inner).push(heard);
        let word = self.words.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
        Box::pin(async move { word.unwrap_or_default() })
    }
}

/// Counts its calls.
#[derive(Default)]
struct Tools(Mutex<usize>);

impl Tools {
    fn ran(&self) -> usize {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ToolExecutor for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn execute(&self, _name: &str, _input: Value, _place: CallPlace) -> ToolResult {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        ToolResult::Ok { output: json!("ran") }
    }
}

/// Says no, and keeps what it was asked.
#[derive(Default)]
struct No(Mutex<Vec<Question>>);

impl ApprovalGate for No {
    async fn approve(&self, question: &Question) -> ApprovalReply {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(question.clone());
        ApprovalReply::Deny
    }
}

/// Runs one turn in Bypass, where nothing else would hold a call back.
async fn turn(hooks: &Arc<Script>, turns: Vec<FakeTurn>) -> (TurnEnd, Session, FakeProvider, Tools, No) {
    let mut session = Session::start(SessionSetup {
        id: "s-1".to_owned(),
        cwd: std::env::temp_dir(),
        model: ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        },
        rules: PermissionRules {
            mode: PermissionMode::Bypass,
            ..PermissionRules::default()
        },
        effort: Effort::Medium,
        system_prompt: "Be brief.".to_owned(),
        bus: EventBus::default(),
        log: None,
    });
    session.set_hooks(Some(Arc::clone(hooks) as Arc<dyn HookRunner>));
    let (provider, tools, gate) = (FakeProvider::new(turns), Tools::default(), No::default());
    let end = session
        .run_turn("go", &provider, &tools, &gate, CancellationToken::new())
        .await;
    (end, session, provider, tools, gate)
}

fn shell() -> FakeTurn {
    FakeTurn::Tool {
        name: "shell".to_owned(),
        input: json!({ "command": "rm x" }),
    }
}

fn text(words: &str) -> FakeTurn {
    FakeTurn::Text(vec![words.to_owned()])
}

fn stop(why: &str) -> Word {
    Word {
        stop: Some(why.to_owned()),
        ..Word::default()
    }
}

fn adds(words: &str) -> Word {
    Word {
        add: vec![words.to_owned()],
        ..Word::default()
    }
}

fn users_words(session: &Session) -> Vec<&str> {
    let words = session.messages.iter().filter_map(|message| match message {
        Message::User { text } => Some(text.as_str()),
        _ => None,
    });
    words.collect()
}

#[tokio::test]
async fn hooks_hear_every_moment_in_order() {
    let hooks = Script::new([]);
    let (end, _, _, tools, _) = turn(&hooks, vec![shell(), text("done")]).await;
    assert_eq!((end, tools.ran()), (TurnEnd::Done("done".to_owned()), 1));
    let heard = ["start false", "before shell", "after shell \"ran\"", "stop false done"];
    assert_eq!(hooks.heard(), heard);
}

#[tokio::test]
async fn a_refused_call_does_not_run_and_the_model_reads_why() {
    let hooks = Script::new([Word::default(), stop("not on Fridays")]);
    let (_, session, _, tools, _) = turn(&hooks, vec![shell(), text("ok")]).await;
    assert_eq!(tools.ran(), 0);
    let read = session.messages.iter().any(|message| {
        matches!(message, Message::Tool { result: ToolResult::Error { message }, .. } if message == "not on Fridays")
    });
    assert!(read, "{:?}", session.messages);
    assert_eq!(hooks.heard(), ["start false", "before shell", "stop false ok"]);
}

#[tokio::test]
async fn a_hook_can_have_the_user_asked_even_in_bypass() {
    let ask = Word {
        ask: Some("it deletes".to_owned()),
        ..Word::default()
    };
    let hooks = Script::new([Word::default(), ask]);
    let (_, _, _, tools, gate) = turn(&hooks, vec![shell(), text("ok")]).await;
    assert_eq!(tools.ran(), 0);
    let asked = gate.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0].verb.as_str(), asked[0].target.as_str()), ("run", "rm x"));
    assert_eq!(asked[0].detail, ["a hook asks: it deletes"]);
}

#[tokio::test]
async fn what_hooks_add_is_read_with_the_next_request() {
    let hooks = Script::new([adds("The build is red."), Word::default(), adds("Format it.")]);
    let (_, session, provider, ..) = turn(&hooks, vec![shell(), text("ok")]).await;
    let requests = provider.requests();
    let told = matches!(&requests[0].messages[0], Message::System { text } if text == "Be brief.\n\nThe build is red.");
    assert!(told, "{:?}", requests[0].messages);
    assert_eq!(users_words(&session), ["go", "From a hook: Format it."]);
    assert_eq!(requests[1].messages.len(), session.messages.len() - 1);
}

#[tokio::test]
async fn a_hook_keeps_a_turn_going_until_it_is_content() {
    let hooks = Script::new([Word::default(), stop("tests fail")]);
    let (end, session, ..) = turn(&hooks, vec![text("one"), text("two")]).await;
    assert_eq!(end, TurnEnd::Done("one\n\ntwo".to_owned()));
    assert_eq!(users_words(&session), ["go", "From a hook: tests fail"]);
    assert_eq!(hooks.heard(), ["start false", "stop false one", "stop true two"]);
}

#[tokio::test]
async fn a_hook_can_end_the_turn() {
    let ends = Word {
        end: true,
        ..Word::default()
    };
    let hooks = Script::new([Word::default(), Word::default(), ends]);
    let (end, _, provider, tools, _) = turn(&hooks, vec![shell(), text("never said")]).await;
    assert_eq!((end, tools.ran(), provider.requests().len()), (TurnEnd::Stopped, 1, 1));
}

#[tokio::test]
async fn the_next_turn_is_not_a_new_start() {
    let hooks = Script::new([]);
    let (_, mut session, ..) = turn(&hooks, vec![text("one")]).await;
    let provider = FakeProvider::new(vec![text("two")]);
    let cancel = CancellationToken::new();
    session
        .run_turn("more", &provider, &Tools::default(), &No::default(), cancel)
        .await;
    assert_eq!(hooks.heard(), ["start false", "stop false one", "stop false two"]);
}
