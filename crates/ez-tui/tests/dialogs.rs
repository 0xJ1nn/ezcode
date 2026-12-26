//! What the keys of each dialog ask the host to do.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::Look;
use ez_protocol::ModelId;
use ez_tui::input::{handle_key, handle_mouse, handle_paste};
use ez_tui::store::{AppState, Screen, SessionAction, TranscriptItem, UiAction};

fn session() -> AppState {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.usage.cache_read_tokens = 43_000;
    state
}

/// The same session once it has something to say a switch in.
fn underway() -> AppState {
    let mut state = session();
    state.apply_event(ez_protocol::Event::MessageUser {
        session_id: state.view.id.clone(),
        message_id: "m-1".to_owned(),
        text: "add billing webhooks".to_owned(),
        images: Vec::new(),
    });
    state
}

#[test]
fn interactive_dialogs_emit_expected_actions() {
    let mut state = underway();
    state.screen = Screen::Models;
    state.query = "openai/gpt-5".to_owned();
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(state.screen, Screen::Session);
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(_, SessionAction::SwitchModel(_))))
    );
    state.apply_event(ez_protocol::Event::ModelSwitched {
        session_id: state.view.id.clone(),
        model: ModelId {
            provider: "openai".to_owned(),
            id: "gpt-5".to_owned(),
        },
    });
    assert!(state.view.transcript.iter().any(|i| matches!(
        i,
        TranscriptItem::Notice { text, .. } if text.contains("cache resets")
    )));

    state.screen = Screen::Settings;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(state.look, Look::Paper);
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Save(settings) if settings == &[ez_core::Setting::Look(Look::Paper)]))
    );

    state.screen = Screen::Loaders;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        state.screen,
        Screen::Loaders,
        "the gallery is a preview; enter picks nothing"
    );

    state.screen = Screen::Login;
    state.selected = 0;
    for ch in "anthropic".chars() {
        handle_key(&mut state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    for ch in ['s', 'k', '1'] {
        handle_key(&mut state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(state.pending_actions.iter().any(|a| matches!(
        a,
        UiAction::SaveKey { provider, key } if provider == "anthropic" && key == "sk1"
    )));
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn ctrl(state: &mut AppState, ch: char) {
    handle_key(state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL));
}

fn write(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
}

#[test]
fn a_missing_key_is_asked_for_and_the_message_waits() {
    let refused = |state: &mut AppState| {
        state.tell(SessionAction::Prompt("add billing webhooks".to_owned()));
        state.needs_key(
            state.view.id.clone(),
            "anthropic",
            "No API key for `anthropic`.".to_owned(),
        );
        state.give_back(&state.view.id.clone(), "add billing webhooks".to_owned());
    };
    let mut state = session();
    refused(&mut state);
    assert_eq!((state.screen, state.connect.is_some()), (Screen::Login, true));
    assert!(!state.view.is_busy(), "no turn runs without a key");
    assert!(
        state.view.transcript.is_empty(),
        "the form says it, so the session does not"
    );
    write(&mut state, "sk1");
    press(&mut state, KeyCode::Enter);
    let save = UiAction::SaveKey {
        provider: "anthropic".to_owned(),
        key: "sk1".to_owned(),
    };
    assert!(state.pending_actions.contains(&save));
    assert_eq!(
        (state.screen, state.view.input.as_str()),
        (Screen::Session, "add billing webhooks")
    );

    state.screen = Screen::Settings;
    refused(&mut state);
    assert_eq!(
        state.screen,
        Screen::Settings,
        "nobody is pulled away from another screen"
    );
    assert!(matches!(
        state.view.transcript.last(),
        Some(TranscriptItem::Error { message, .. }) if message.contains("No API key")
    ));
}

#[test]
fn typing_in_the_picker_searches_the_models() {
    let mut state = session();
    (state.screen, state.tab, state.selected) = (Screen::Models, 0, 0);
    write(&mut state, "sonnet");
    assert_eq!((state.tab, state.query.as_str()), (0, "sonnet"));
    assert_eq!(state.view.input, "", "nothing goes into the prompt");
}

#[test]
fn a_switch_names_the_model_before_it() {
    let mut state = underway();
    (state.screen, state.tab, state.selected) = (Screen::Models, 0, 0);
    state.query = "deepseek/deepseek-flash".to_owned();
    press(&mut state, KeyCode::Enter);
    let picked = state.view.model.clone();
    let id = state.view.id.clone();
    let said = |state: &mut AppState| {
        state.apply_event(ez_protocol::Event::ModelSwitched {
            session_id: id.clone(),
            model: picked.clone(),
        });
        match state.view.transcript.last() {
            Some(TranscriptItem::Notice { text, .. }) => text.clone(),
            _ => String::new(),
        }
    };
    let first = said(&mut state);
    assert!(first.starts_with("switched anthropic/claude-sonnet-5-5 -> "), "{first}");

    state.view.switched_from = Some(ModelId {
        provider: String::new(),
        id: String::new(),
    });
    assert_eq!(said(&mut state), "using deepseek/deepseek-flash");
}

#[test]
fn login_keys_never_reach_the_prompt_and_close_clears_the_field() {
    let mut state = session();
    state.needs_key(
        state.view.id.clone(),
        "anthropic",
        "No API key for `anthropic`.".to_owned(),
    );
    state.pending_actions.clear();
    for ch in "sk-live- abcdef".chars() {
        press(&mut state, KeyCode::Char(ch));
    }
    ctrl(&mut state, 'w');
    assert_eq!(state.login_input, "sk-live- ");
    ctrl(&mut state, 'u');
    assert!(state.login_input.is_empty());

    handle_paste(&mut state, "sk-abc\r\ndef");
    assert_eq!(state.login_input, "sk-abcdef");
    ctrl(&mut state, 'v');
    for code in [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::F(1),
    ] {
        press(&mut state, code);
    }
    ctrl(&mut state, 'a');
    ctrl(&mut state, 'e');
    ctrl(&mut state, 's');
    ctrl(&mut state, 'n');
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('p'), KeyModifiers::ALT));
    assert_eq!(state.login_input, "sk-abcdef");
    assert!(state.view.input.is_empty());
    assert!(state.input_history.is_empty());
    assert!(state.pending_actions.is_empty());
    assert!(state.toast.is_none());
    assert!(state.view.transcript.is_empty());
    assert_eq!(state.screen, Screen::Login);

    press(&mut state, KeyCode::Esc);
    assert!(state.connect.is_none() && !state.key_awaited && state.login_input.is_empty());

    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Char('x'));
    ctrl(&mut state, 'c');
    assert!(state.connect.is_none() && state.login_input.is_empty());
    assert!(state.view.input.is_empty() && state.toast.is_none());
}

#[test]
fn key_awaited_survives_an_empty_enter_and_a_provider_click() {
    let mut state = session();
    let id = state.view.id.clone();
    state.needs_key(id.clone(), "anthropic", "No API key for `anthropic`.".to_owned());
    assert!(state.key_awaited && state.connect.is_some());

    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_none());
    assert!(state.key_awaited, "an empty enter still waits for the key");

    state.add_hit(ratatui::layout::Rect::new(0, 0, 10, 1), "login:row:1");
    handle_mouse(
        &mut state,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 0,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(state.selected, 1);
    assert!(state.key_awaited, "picking another row still waits for the key");

    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_some() && state.key_awaited);
    press(&mut state, KeyCode::Esc);
    assert!(state.connect.is_none() && !state.key_awaited);

    state.screen = Screen::Session;
    state.needs_key(id.clone(), "anthropic", "No API key for `anthropic`.".to_owned());
    assert!(state.connect.is_some() && state.key_awaited);
    ctrl(&mut state, 'c');
    assert!(state.connect.is_none() && !state.key_awaited);

    for leave in [
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    ] {
        state.screen = Screen::Session;
        state.needs_key(id.clone(), "anthropic", "No API key for `anthropic`.".to_owned());
        press(&mut state, KeyCode::Enter);
        assert!(state.connect.is_none() && state.key_awaited);
        handle_key(&mut state, leave);
        assert!(!state.key_awaited, "{leave:?} on the list no longer waits for the key");
    }
}

#[test]
fn typing_on_the_provider_list_reaches_neither_the_form_nor_the_prompt() {
    let mut state = session();
    state.insert_input("draft");
    (state.screen, state.selected) = (Screen::Login, 2);
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    handle_key(&mut state, KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    handle_paste(&mut state, "sk-secret");
    assert_eq!(state.query, "sk-secret");
    for letter in ['a', 'j', 'u', 'w', 'c'] {
        ctrl(&mut state, letter);
    }
    let mode = state.view.mode;
    for code in [
        KeyCode::Delete,
        KeyCode::Left,
        KeyCode::Home,
        KeyCode::PageUp,
        KeyCode::BackTab,
    ] {
        press(&mut state, code);
    }
    assert_eq!((state.view.input.as_str(), state.view.input_cursor), ("draft", 5));
    assert_eq!((state.view.mode, state.view.scroll), (mode, 0));
    assert!(state.connect.is_none());
    assert!(state.login_input.is_empty());
    state.toast = None;
    assert!(state.toast.is_none());
    state.query.clear();
    state.selected = 1;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(state.connect.is_some());
}

#[test]
fn typing_on_a_screen_without_a_prompt_leaves_the_draft_alone() {
    let mut state = session();
    state.insert_input("draft");
    for screen in [
        Screen::Settings,
        Screen::Usage,
        Screen::Context,
        Screen::Doctor,
        Screen::Diff,
        Screen::Loaders,
    ] {
        state.screen = screen;
        for code in [KeyCode::Char('x'), KeyCode::Backspace, KeyCode::Delete, KeyCode::Enter] {
            press(&mut state, code);
        }
        handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
        handle_paste(&mut state, "pasted");
        ctrl(&mut state, 'u');
        assert_eq!(state.view.input, "draft", "{screen:?}");
    }
}

#[test]
fn a_click_away_from_the_key_form_drops_the_typed_key() {
    for target in ["key:back", "key:keys", "header:needs"] {
        let mut state = session();
        state.needs_key(
            state.view.id.clone(),
            "anthropic",
            "No API key for `anthropic`.".to_owned(),
        );
        state.login_input = "sk-secret".to_owned();
        state.add_hit(ratatui::layout::Rect::new(3, 3, 5, 1), target);
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 4,
            row: 3,
            modifiers: KeyModifiers::NONE,
        };
        handle_mouse(&mut state, click);
        // The button named after escape does what the key does: it closes the form only.
        assert_eq!(state.screen == Screen::Login, target == "key:back", "{target}");
        assert!(state.login_input.is_empty() && state.connect.is_none(), "{target}");
        assert!(!state.key_awaited, "{target}");
    }
}
