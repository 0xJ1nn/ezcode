//! The key of a provider: asked about before it is saved, and never mixed up with another.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::{KeyCheck, UiAction};
use ez_tui::input::{handle_key, handle_paste};
use ez_tui::store::{AppState, Screen};
use providers::{connected, entry, fresh, open_form, press, write};

mod frame;
mod providers;
mod shots;

fn text(state: &mut AppState) -> String {
    frame::rows(state, 120, 36).join("\n")
}

fn shoot(name: &str, state: &mut AppState) {
    for (width, height) in [(120, 36), (80, 24)] {
        shots::snapshot_screen(name, state, width, height);
    }
}

/// The number of the check of a key that was asked for last.
fn asked(state: &AppState) -> Option<u64> {
    state.pending_actions.iter().rev().find_map(|action| match action {
        UiAction::CheckKey { number, .. } => Some(*number),
        _ => None,
    })
}

fn saves_key(state: &AppState, wanted: &str) -> bool {
    let is_it = |action: &UiAction| matches!(action, UiAction::SaveKey { key, .. } if key == wanted);
    state.pending_actions.iter().any(is_it)
}

/// The list of models at the key of Anthropic, which is not connected.
fn at_the_key() -> AppState {
    let mut state = connected(Screen::Home);
    state.catalog.merge(vec![entry("anthropic", "claude-haiku-5-5")]);
    let mut anthropic = providers::provider("anthropic", "Anthropic");
    anthropic.docs = Some("https://docs.anthropic.com/keys".to_owned());
    providers::add_provider(&mut state.catalog, anthropic);
    open_form(&mut state, "anthropic");
    state
}

#[test]
fn a_pasted_key_is_asked_about_at_once_and_saved_with_enter() {
    let mut state = at_the_key();
    handle_paste(&mut state, "a-made-up-secret-key-34-characters\n");
    assert!(text(&mut state).contains("Asking Anthropic"));
    let number = asked(&state).unwrap_or_default();
    state.key_checked(number, KeyCheck::Works);
    shoot("models_key", &mut state);
    assert!(!text(&mut state).contains("sk-ant"));
    assert!(
        !saves_key(&state, "a-made-up-secret-key-34-characters"),
        "not before Enter"
    );
    press(&mut state, KeyCode::Enter);
    assert!(saves_key(&state, "a-made-up-secret-key-34-characters"));
    assert!(state.login_input.is_empty() && state.connect.is_none());
    let shown = text(&mut state);
    assert!(shown.contains("›   claude-haiku-5-5"), "its models come next: {shown}");
}

#[test]
fn a_refused_key_is_not_saved_and_a_late_answer_about_another_key_does_not_count() {
    let mut state = at_the_key();
    write(&mut state, "a-made-up-wrong-keys-34-characters");
    assert_eq!(asked(&state), None, "a key being typed is asked about with Enter");
    press(&mut state, KeyCode::Enter);
    let first = asked(&state).unwrap_or_default();
    state.key_checked(first, KeyCheck::Refused(401));
    shoot("models_key_refused", &mut state);
    assert!(!saves_key(&state, "a-made-up-wrong-keys-34-characters"));

    handle_key(&mut state, KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert!(!text(&mut state).contains("refused"), "that was about the key before");
    write(&mut state, "sk-right");
    press(&mut state, KeyCode::Enter);
    state.key_checked(first, KeyCheck::Refused(401));
    assert!(text(&mut state).contains("Asking"));
    let second = asked(&state).unwrap_or_default();
    state.key_checked(second, KeyCheck::Works);
    assert!(saves_key(&state, "sk-right"), "saved as soon as it is known to work");
    assert!(state.connect.is_none());
}

#[test]
fn a_key_nobody_can_check_is_saved_only_after_the_user_has_read_why() {
    let mut state = at_the_key();
    write(&mut state, "sk-1");
    press(&mut state, KeyCode::Enter);
    let number = asked(&state).unwrap_or_default();
    state.key_checked(number, KeyCheck::Unknown("no connection".to_owned()));
    assert!(text(&mut state).contains("Could not ask Anthropic: no connection."));
    assert!(!saves_key(&state, "sk-1"));
    press(&mut state, KeyCode::Enter);
    assert!(saves_key(&state, "sk-1"));
}

#[test]
fn an_empty_key_is_not_taken_and_the_page_about_keys_opens() {
    let mut state = at_the_key();
    press(&mut state, KeyCode::Enter);
    assert!(text(&mut state).contains("Paste a key first"));
    write(&mut state, "s");
    assert!(
        !text(&mut state).contains("Paste a key first"),
        "it is being written now"
    );
    press(&mut state, KeyCode::Backspace);
    assert!(text(&mut state).contains("No key yet? docs.anthropic.com opens with ^o"));
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    let page = UiAction::OpenPage("https://docs.anthropic.com/keys".to_owned());
    assert_eq!(state.pending_actions.last(), Some(&page));
}

#[test]
fn an_answer_about_the_key_of_one_provider_is_not_taken_for_another() {
    let mut state = at_the_key();
    handle_paste(&mut state, "sk-one");
    let first = asked(&state).unwrap_or_default();
    press(&mut state, KeyCode::Esc);
    open_form(&mut state, "openrouter");
    write(&mut state, "sk-two");
    press(&mut state, KeyCode::Enter);
    state.key_checked(first, KeyCheck::Works);
    assert!(!saves_key(&state, "sk-two"), "nobody has said anything about this one");
    state.key_checked(asked(&state).unwrap_or_default(), KeyCheck::Works);
    assert!(saves_key(&state, "sk-two"));
}

#[test]
fn keys_are_looked_for_again_when_the_first_list_of_providers_arrives() {
    let mut state = fresh(Screen::Models);
    let mut longer = state.catalog.clone();
    providers::add_provider(&mut longer, providers::provider("opencode-go", "OpenCode Go"));
    state.take_models(longer.clone());
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);
    state.take_models(longer);
    assert_eq!(state.pending_actions.len(), 1, "the same list asks for nothing");
}

#[test]
fn another_server_takes_name_address_and_key_and_then_any_model_by_name() {
    let mut state = connected(Screen::Home);
    open_form(&mut state, "another server");
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "https://models.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-9");
    shoot("models_server", &mut state);
    press(&mut state, KeyCode::Enter);
    let address = state.pending_actions.iter().rev().find_map(|action| match action {
        UiAction::CheckKey { address, .. } => address.clone(),
        _ => None,
    });
    assert_eq!(address.as_deref(), Some("https://models.example/v1"));
    state.key_checked(asked(&state).unwrap_or_default(), KeyCheck::Open);
    assert!(saves_key(&state, "sk-9"));
    assert!(text(&mut state).contains("No models are listed here."));
    state.catalog.merge(vec![entry("lab-1", "swift-9")]);
    write(&mut state, "swift");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, entry("lab-1", "swift-9").model_id());
}

#[test]
fn what_is_found_later_leaves_the_picked_row_picked() {
    let mut state = fresh(Screen::Home);
    state.open_models();
    press(&mut state, KeyCode::Down);
    assert!(text(&mut state).contains("› ○ OpenAI"));
    let ready = |name: &str| providers::ready(name, "configured");
    state.checked(vec![ready("opencode-go"), ready("deepseek")]);
    assert!(text(&mut state).contains("› ○ OpenAI"));
}
