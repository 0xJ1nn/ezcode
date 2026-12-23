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
