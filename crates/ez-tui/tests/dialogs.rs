//! What the keys of each dialog ask the host to do.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::Look;
use ez_protocol::ModelId;
use ez_tui::input::handle_key;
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

#[test]
fn interactive_dialogs_emit_expected_actions() {
    let mut state = session();
    state.screen = Screen::Models;
    state.tab = 0;
    state.selected = 1;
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
    assert_eq!((state.screen, state.login_editing), (Screen::Login, true));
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
fn typing_in_the_picker_searches_the_models_from_every_tab() {
    for tab in 0..3 {
        let mut state = session();
        (state.screen, state.tab, state.selected) = (Screen::Models, tab, 0);
        write(&mut state, "sonnet");
        assert_eq!((state.tab, state.query.as_str()), (1, "sonnet"));
        assert_eq!(state.view.input, "", "nothing goes into the prompt");
    }
}

#[test]
fn a_switch_names_the_model_before_it() {
    let mut state = session();
    (state.screen, state.tab, state.selected) = (Screen::Models, 0, 1);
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
