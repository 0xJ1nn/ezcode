use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use rune::{Env, Key, KeyEvent, Runtime};
use serde_json::json;

use ez_protocol::{
    ApprovalReply, Config, Doing, Effort, Event, ModelId, ModelList, PendingApproval, PermissionMode, Question,
    SavedSession, SessionAction, Setting, TokenUsage, UiAction, UiUpdate,
};

use super::{Live, Way};
use crate::app::app;
use crate::background::Texture;
use crate::menu::Menu;
use crate::session::{Choices, Part, Standing};
use crate::style::{Behind, Style};
use crate::window::Window;

/// A server that says what it is told to say, and remembers what it is asked for.
#[derive(Default, Clone)]
struct Said {
    asked: Rc<RefCell<Vec<UiAction>>>,
    news: Rc<RefCell<VecDeque<UiUpdate>>>,
}

impl Way for Said {
    fn act(&self, action: UiAction) {
        self.asked.borrow_mut().push(action);
    }

    fn next(&self) -> Option<UiUpdate> {
        self.news.borrow_mut().pop_front()
    }
}

struct Test {
    window: Runtime<Window>,
    server: Said,
}

impl Test {
    fn says(&mut self, news: impl IntoIterator<Item = UiUpdate>) {
        self.server.news.borrow_mut().extend(news);
        self.frames();
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.window.frame(1.0 / 60.0);
        }
    }

    fn types(&mut self, words: &str) {
        self.window.click("message");
        for letter in words.chars() {
            self.window.key(KeyEvent::from(Key::Text(letter.to_string())));
            self.window.frame(1.0 / 60.0);
        }
    }

    fn sends(&mut self, words: &str) {
        self.types(words);
        self.window.key(KeyEvent::from(Key::Enter));
        self.frames();
    }

    /// What was asked of the server since the last time.
    fn asked(&self) -> Vec<UiAction> {
        self.server.asked.take()
    }

    fn standing(&self, id: &str) -> Option<Standing> {
        let row = self.window.state.sessions.iter().find(|row| row.id == id);
        row.map(|row| row.standing)
    }
}

fn empty() -> Window {
    let choices = Choices {
        mode: PermissionMode::Ask,
        crew: None,
        model: String::new(),
        provider: String::new(),
        effort: Effort::Medium,
        levels: Vec::new(),
    };
    let style = Style {
        behind: Behind::Nothing,
        ..Style::default()
    };
    Window::new(style, Texture::Dots, choices)
}

fn saved(id: &str, folder: &str) -> SavedSession {
    SavedSession {
        id: id.to_owned(),
        title: format!("Title of {id}"),
        folder: folder.to_owned(),
        model: "acme/fast".to_owned(),
        turns: 1,
        active_at: 1,
    }
}

fn doing(id: &str, asks: bool, at_work: bool) -> Doing {
    Doing {
        id: id.to_owned(),
        asks,
        at_work,
    }
}

fn models() -> Result<ModelList, serde_json::Error> {
    let entry = |id: &str, label: &str| {
        serde_json::from_value(json!({
            "provider": "acme", "id": id, "label": label, "context_window": 1000, "local": false,
            "supports_tools": true, "thinks": {"levels": ["low", "high", "max"], "can_stop": false, "budget": false},
        }))
    };
    let mut list = ModelList::default();
    list.merge(vec![entry("fast", "Acme Fast")?, entry("deep", "Acme Deep")?]);
    Ok(list)
}

/// A window whose server knows two sessions, two models and one provider that can be used.
fn opened() -> Test {
    let window = app(empty, &[]).headless_runtime((1200.0, 800.0), Env::new(true, 1.0));
    let server = Said::default();
    let mut test = Test { window, server };
    test.window.state.live = Some(Live::new(Box::new(test.server.clone())));
    let config = Config {
        provider: "acme".to_owned(),
        model: "fast".to_owned(),
        effort: Effort::High,
        ..Config::default()
    };
    test.says([
        UiUpdate::Settings(Box::new(config)),
        UiUpdate::Models(models().unwrap_or_default()),
        UiUpdate::Usable(vec!["acme".to_owned()]),
        UiUpdate::Sessions(vec![saved("a", "/work/checkout"), saved("b", "/work/site")]),
    ]);
    test
}

#[test]
fn it_opens_with_the_saved_sessions_and_the_settings() {
    let test = opened();
    let window = &test.window.state;
    let projects: Vec<&str> = window.sessions.iter().map(|row| row.project.as_str()).collect();
    assert_eq!(projects, ["checkout", "site"]);
    assert_eq!(window.project, Some(PathBuf::from("/work/checkout")));
    assert_eq!(window.choices.model, "Acme Fast");
    assert_eq!(window.choices.levels, [Effort::Low, Effort::High, Effort::Max]);
    assert_eq!(window.choices.level(), Some(Effort::High));
}

#[test]
fn the_first_message_begins_the_session_with_the_chosen_mode() -> Result<(), String> {
    let mut test = opened();
    test.window.state.set_mode(PermissionMode::Build);
    test.asked();
    test.sends("Add tests");
    let id = test.window.state.shown.clone().ok_or("no session began")?;
    assert_eq!(
        test.asked(),
        [
            UiAction::Begin(id.clone(), PathBuf::from("/work/checkout")),
            UiAction::Session(id.clone(), SessionAction::SetMode(PermissionMode::Build)),
            UiAction::Session(id.clone(), SessionAction::Prompt("Add tests".to_owned())),
        ]
    );
    let rows = &test.window.state.sessions;
    assert_eq!((rows.len(), rows[0].title.as_str()), (3, "Add tests"));
    assert_eq!(test.window.state.choices.mode, PermissionMode::Build);

    // Once the server has saved it, it is still there only once.
    test.says([UiUpdate::Sessions(vec![
        saved(&id, "/work/checkout"),
        saved("a", "/work/checkout"),
    ])]);
    assert_eq!(test.window.state.sessions.len(), 2);
    Ok(())
}

#[test]
fn a_session_opens_once_and_keeps_what_was_typed_for_it() {
    let mut test = opened();
    test.window.click("session-a");
    assert_eq!(test.asked(), [UiAction::Open("a".to_owned())]);
    test.types("half a thought");
    test.window.click("session-b");
    test.asked();
    assert!(test.window.state.typed.text.is_empty());
    test.window.click("session-a");
    assert_eq!(test.window.state.typed.text.to_string(), "half a thought");
    let asked = test.asked();
    assert!(!asked.contains(&UiAction::Open("a".to_owned())), "{asked:?}");
}

#[test]
fn a_session_that_finished_while_you_looked_elsewhere_is_ready() {
    let mut test = opened();
    test.window.click("session-a");
    test.says([UiUpdate::Doing(vec![doing("a", false, true), doing("b", false, true)])]);
    assert_eq!(test.standing("b"), Some(Standing::Working));
    test.says([UiUpdate::Doing(vec![doing("b", true, true)])]);
    assert_eq!(test.standing("a"), Some(Standing::Done), "you saw it finish");
    assert_eq!(test.standing("b"), Some(Standing::NeedsYou));
    test.says([UiUpdate::Doing(Vec::new())]);
    assert_eq!(test.standing("b"), Some(Standing::Ready));
    test.window.click("session-b");
    test.frames();
    assert_eq!(test.standing("b"), Some(Standing::Done));
}

#[test]
fn what_happens_in_another_session_stays_there() {
    let mut test = opened();
    test.window.click("session-a");
    test.says([UiUpdate::Notice("b".to_owned(), "Only for b".to_owned())]);
    assert!(test.window.state.tale.talk.is_empty());
    test.window.click("session-b");
    assert_eq!(test.window.state.tale.talk.len(), 1);
}

#[test]
fn a_missing_key_can_be_tried_again() {
    let mut test = opened();
    test.window.click("session-a");
    test.says([UiUpdate::NoKey {
        session_id: "a".to_owned(),
        provider: "acme".to_owned(),
        message: String::new(),
    }]);
    assert!(matches!(
        test.window.state.tale.talk.last(),
        Some(Part::Trouble { again: true, .. })
    ));
    test.asked();
    test.window.state.try_again();
    assert_eq!(test.asked(), [UiAction::Session("a".to_owned(), SessionAction::Retry)]);
    assert!(test.window.state.tale.talk.is_empty());
}

#[test]
fn a_model_and_an_effort_are_chosen_and_kept() -> Result<(), String> {
    let mut test = opened();
    test.window.click("session-a");
    test.asked();
    test.window.click("model");
    assert_eq!(test.window.state.menu, Some(Menu::Model));
    let offers = &test.window.state.offers;
    let at = offers.iter().position(|offer| offer.name == "Acme Deep");
    let at = at.ok_or("it is not offered")?;
    test.window.state.pick_model(at);
    let deep = ModelId {
        provider: "acme".to_owned(),
        id: "deep".to_owned(),
    };
    assert_eq!(
        test.asked(),
        [
            UiAction::Session("a".to_owned(), SessionAction::SwitchModel(deep.clone())),
            UiAction::Save(vec![Setting::Model(deep)]),
        ]
    );
    assert_eq!(test.window.state.choices.model, "Acme Deep");
    assert_eq!(test.window.state.menu, None);
    Ok(())
}

#[test]
fn escape_stops_the_work_and_nothing_else() {
    let mut test = opened();
    test.window.click("session-a");
    test.asked();
    test.window.key(KeyEvent::from(Key::Escape));
    assert!(test.asked().is_empty(), "nothing was running");
    test.says([UiUpdate::Doing(vec![doing("a", false, true)])]);
    test.window.key(KeyEvent::from(Key::Escape));
    assert_eq!(test.asked(), [UiAction::Session("a".to_owned(), SessionAction::Cancel)]);
}

#[test]
fn an_answer_goes_to_the_question_it_was_given_for() {
    let mut test = opened();
    test.window.click("session-a");
    test.asked();
    test.window.state.answer(7, ApprovalReply::Deny);
    let reply = SessionAction::Approve(7, ApprovalReply::Deny);
    assert_eq!(test.asked(), [UiAction::Session("a".to_owned(), reply)]);
}

#[test]
fn a_message_that_was_not_sent_comes_back() {
    let mut test = opened();
    test.window.click("session-a");
    test.sends("Hello");
    assert_eq!(test.window.state.tale.talk.len(), 1);
    test.says([UiUpdate::GiveBack("a".to_owned(), "Hello".to_owned())]);
    assert!(test.window.state.tale.talk.is_empty());
    assert_eq!(test.window.state.typed.text.to_string(), "Hello");
}

#[test]
fn an_answer_appears_as_it_is_written() {
    let mut test = opened();
    test.window.click("session-a");
    let part = |text: &str| {
        UiUpdate::Event(Event::MessageDelta {
            session_id: "a".to_owned(),
            message_id: "m-1".to_owned(),
            text: text.to_owned(),
        })
    };
    test.says([part("Retries "), part("wait now.")]);
    assert!(matches!(test.window.state.tale.talk.as_slice(), [Part::Answer(blocks)] if blocks.len() == 1));
}

#[test]
fn the_cards_know_what_is_to_be_done_and_how_much_the_model_holds() {
    let mut test = opened();
    test.window.click("session-a");
    let usage = TokenUsage {
        input_tokens: 200,
        output_tokens: 50,
        cache_read_tokens: 130,
        cache_write_tokens: 0,
    };
    test.says([
        UiUpdate::Event(Event::ToolCall {
            session_id: "a".to_owned(),
            call_id: "c-1".to_owned(),
            name: "todo".to_owned(),
            input: json!({"items": [{"text": "Add retries", "status": "in_progress"}]}),
        }),
        UiUpdate::Event(Event::MessageDone {
            session_id: "a".to_owned(),
            message_id: "m-1".to_owned(),
            usage,
            truncated: false,
        }),
    ]);
    let window = &test.window.state;
    assert_eq!(window.tale.facts.todo.len(), 1);
    assert_eq!((window.tale.facts.held, window.room), (380, Some(1000)));
}

#[test]
fn a_question_shows_in_the_list_and_words_answer_it() {
    let mut test = opened();
    test.window.click("session-a");
    let question = PendingApproval {
        number: 1,
        question: Question {
            verb: "run".to_owned(),
            target: "cargo test".to_owned(),
            detail: Vec::new(),
            untrusted: true,
        },
        open: false,
    };
    test.says([
        UiUpdate::Ask("a".to_owned(), question),
        UiUpdate::Doing(vec![doing("a", true, true)]),
    ]);
    let row = test.window.state.sessions.iter().find(|row| row.id == "a");
    assert_eq!(row.and_then(|row| row.waits.as_deref()), Some("Run cargo test?"));
    test.asked();

    // After reading from the web, nothing is allowed for longer than once.
    assert!(test.window.state.tale.ask.as_ref().is_some_and(|ask| !ask.always));
    test.sends("Only the parser tests");
    let reply = SessionAction::Approve(1, ApprovalReply::Reply("Only the parser tests".to_owned()));
    assert_eq!(test.asked(), [UiAction::Session("a".to_owned(), reply)]);
    assert!(test.window.state.tale.ask.is_none());
    assert_eq!(test.window.state.tale.talk.len(), 1);
}

#[test]
fn the_next_message_can_be_typed_right_after_the_first() {
    let mut test = opened();
    test.sends("One");
    for letter in "Two".chars() {
        test.window.key(KeyEvent::from(Key::Text(letter.to_string())));
        test.window.frame(1.0 / 60.0);
    }
    assert_eq!(test.window.state.typed.text.to_string(), "Two");
}
