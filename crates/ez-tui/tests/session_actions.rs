//! Tab keys, queue focus, compact/rewind numbers, effort, commit and model windows.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::{Event, MemberState, ModelId};
use ez_tui::input::{handle_key, handle_paste};
use ez_tui::store::{AppState, Screen, SessionAction, TranscriptItem, UiAction};

mod frame;

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

fn session() -> AppState {
    let mut state = AppState::new(Screen::Session, "~/checkout", model());
    state.view.id = "s-1".to_owned();
    state.view.transcript.push(TranscriptItem::note("ready"));
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn alt(state: &mut AppState, letter: char) {
    handle_key(state, KeyEvent::new(KeyCode::Char(letter), KeyModifiers::ALT));
}

fn alt_code(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::ALT));
}

fn text(state: &mut AppState, w: u16, h: u16) -> String {
    frame::rows(state, w, h).join("\n")
}

fn named(state: &mut AppState, title: &str) {
    state.new_session();
    state.view.id = title.to_owned();
    state.view.title = title.to_owned();
    state.view.transcript = vec![TranscriptItem::note(title)];
}

fn three_tabs() -> AppState {
    let mut state = session();
    state.view.id = "a".to_owned();
    state.view.title = "a".to_owned();
    named(&mut state, "b");
    named(&mut state, "c");
    state
}

#[test]
fn tab_keys_cycle_wrap_and_close_the_current_tab() {
    let mut state = three_tabs();
    assert_eq!(state.view.title, "c");
    alt_code(&mut state, KeyCode::Right);
    assert_eq!((state.screen, state.view.title.as_str()), (Screen::Session, "a"));
    alt_code(&mut state, KeyCode::Left);
    assert_eq!(state.view.title, "c");
    alt_code(&mut state, KeyCode::Left);
    assert_eq!(state.view.title, "b");
    alt(&mut state, 'w');
    assert_eq!(state.view.title, "c");
    assert_eq!(state.pending_actions.last(), Some(&UiAction::Close("b".to_owned())));

    state.screen = Screen::Palette;
    state.query = "tab".to_owned();
    let palette = text(&mut state, 120, 40);
    for needle in [
        "next tab",
        "previous tab",
        "close tab",
        "alt+right",
        "alt+left",
        "alt+w",
    ] {
        assert!(palette.contains(needle), "palette missing {needle}: {palette}");
    }

    state.screen = Screen::Session;
    state.apply_event(Event::Status {
        session_id: "c".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Thinking,
    });
    alt(&mut state, 'w');
    assert_eq!(state.view.title, "c");
    assert_eq!(
        state.toast.as_ref().map(|toast| toast.0.as_str()),
        Some("still working")
    );
    state.apply_event(Event::Status {
        session_id: "c".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Idle,
    });
    alt(&mut state, 'w');
    assert_eq!(state.view.title, "a");
    alt(&mut state, 'w');
    assert_eq!(state.screen, Screen::Home);
    assert!(state.view.is_empty());
}

fn working() -> AppState {
    let mut state = session();
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "add billing webhooks".to_owned(),
        images: Vec::new(),
    });
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Tool,
    });
    state.view.queued = vec!["one".to_owned(), "two".to_owned(), "three".to_owned()];
    state
}

#[test]
fn queue_focus_blocks_paste_targets_selected_item_and_keeps_focus_on_refused_edit() {
    let mut state = working();
    alt(&mut state, 'q');
    assert_eq!(state.queue_focus, Some(0));
    handle_paste(&mut state, "pasted text");
    assert!(
        state.view.input.is_empty(),
        "a paste does not reach the prompt while the queue has focus"
    );
    press(&mut state, KeyCode::Down);
    assert_eq!(state.queue_focus, Some(1));
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
    assert!(
        state.view.queued == ["one", "three"],
        "Ctrl+G acts on the highlighted message: {:?}",
        state.view.queued
    );
    assert!(state.pending_actions.iter().any(|action| matches!(
        action,
        UiAction::Session(id, SessionAction::SteerNow(text)) if id == "s-1" && text == "two"
    )));
    state.view.input = "typing".to_owned();
    state.queue_focus = Some(0);
    press(&mut state, KeyCode::Char('e'));
    assert_eq!(state.queue_focus, Some(0), "a refused edit keeps focus");
    assert_eq!(state.view.input, "typing");

    let mut state = working();
    alt(&mut state, 'q');
    press(&mut state, KeyCode::Down);
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    assert!(
        state.pending_actions.iter().any(|action| matches!(
            action,
            UiAction::Session(id, SessionAction::Steer(text)) if id == "s-1" && text == "two"
        )),
        "{:?}",
        state.pending_actions
    );
}

fn told(action: SessionAction) -> UiAction {
    UiAction::Session("s-1".to_owned(), action)
}

#[test]
fn queue_focus_steers_edits_drops_and_leaves_with_the_keyboard() {
    let mut state = working();
    let before = text(&mut state, 120, 40);
    assert!(before.contains("alt+q actions"), "{before}");
    alt(&mut state, 'q');
    assert_eq!(state.queue_focus, Some(0));
    let focused = text(&mut state, 120, 40);
    assert!(
        focused.contains("queue actions") && focused.contains("↑↓ pick"),
        "{focused}"
    );
    assert!(focused.contains("›"), "{focused}");

    press(&mut state, KeyCode::Char('z'));
    assert!(
        state.view.input.is_empty(),
        "typing does not reach the prompt while focused"
    );
    press(&mut state, KeyCode::Down);
    assert_eq!(state.queue_focus, Some(1));
    press(&mut state, KeyCode::Char('s'));
    assert_eq!(state.view.queued, ["one", "three"]);
    assert_eq!(
        state.pending_actions,
        [
            told(SessionAction::Unqueue("two".to_owned())),
            told(SessionAction::Steer("two".to_owned())),
        ]
    );
    state.pending_actions.clear();
    assert_eq!(state.queue_focus, Some(1));
    press(&mut state, KeyCode::Char('n'));
    assert_eq!(state.view.queued, ["one"]);
    assert_eq!(
        state.pending_actions,
        [
            told(SessionAction::Unqueue("three".to_owned())),
            told(SessionAction::SteerNow("three".to_owned())),
        ]
    );
    state.pending_actions.clear();
    assert_eq!(state.queue_focus, Some(0));
    press(&mut state, KeyCode::Char('x'));
    assert!(state.view.queued.is_empty());
    assert_eq!(state.queue_focus, None);
    assert_eq!(state.pending_actions, [told(SessionAction::Unqueue("one".to_owned()))]);

    let mut state = working();
    alt(&mut state, 'q');
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Char('e'));
    assert_eq!((state.view.input.as_str(), state.view.queued.len()), ("two", 2));
    assert_eq!(state.queue_focus, None);

    let mut state = working();
    alt(&mut state, 'q');
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.queue_focus, None);
    press(&mut state, KeyCode::Char('q'));
    assert_eq!(state.view.input, "q");
    alt(&mut state, 'q');
    alt(&mut state, 'q');
    assert_eq!(state.queue_focus, None);

    let mut state = working();
    state.insert_input("draft");
    alt(&mut state, 'q');
    assert_eq!(state.queue_focus, None);
    assert_eq!(
        state.toast.as_ref().map(|toast| toast.0.as_str()),
        Some("the prompt is in use")
    );
}

#[test]
fn typing_reaches_the_prompt_once_the_queue_is_empty() {
    let mut state = working();
    alt(&mut state, 'q');
    // As when the session takes the messages itself, or a click drops the last one.
    state.view.queued.clear();
    handle_paste(&mut state, "pasted ");
    press(&mut state, KeyCode::Char('x'));
    assert_eq!((state.view.input.as_str(), state.queue_focus), ("pasted x", None));
}

#[test]
fn escape_on_a_key_forgets_what_was_typed() {
    let mut state = session();
    let form = |state: &mut AppState| {
        state.open_screen(Screen::Login);
        state.query = "anthropic".to_owned();
        state.selected = 1;
        press(state, KeyCode::Enter);
        assert!(state.connect.is_some());
        state.key_awaited = true;
    };
    form(&mut state);
    press(&mut state, KeyCode::Char('d'));
    press(&mut state, KeyCode::Esc);
    assert!(state.login_input.is_empty() && state.connect.is_none() && !state.key_awaited);
    assert_eq!(state.screen, Screen::Login);

    form(&mut state);
    press(&mut state, KeyCode::Char('d'));
    state.open_screen(Screen::Keys);
    assert_eq!(state.screen, Screen::Keys);
    assert!(state.login_input.is_empty() && state.connect.is_none() && !state.key_awaited);
}
