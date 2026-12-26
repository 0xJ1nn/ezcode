//! Setup: five steps that change nothing until something is picked, and a key that is asked about first.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::{Look, PermissionMode, Setting};
use ez_models::KeyCheck;
use ez_tui::input::{handle_key, handle_paste};
use ez_tui::store::setup::Step;
use ez_tui::store::{AppState, Screen, UiAction};
use ez_tui::theme::Palette;
use providers::{connected, entry, fresh, press, ready, write};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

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

fn step(state: &AppState) -> Step {
    assert_eq!(state.screen, Screen::Onboarding);
    Step::at(state.tab)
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

/// Setup at the key of Anthropic, which is not connected.
fn at_the_key() -> AppState {
    let mut state = connected(Screen::Home);
    state.catalog.merge(vec![entry("anthropic", "claude-haiku-5-5")]);
    let mut anthropic = providers::provider("anthropic", "Anthropic");
    anthropic.docs = Some("https://docs.anthropic.com/keys".to_owned());
    state.catalog.merge_providers(vec![anthropic]);
    state.open_setup_at(Step::Provider);
    for _ in 0..3 {
        press(&mut state, KeyCode::Down);
    }
    press(&mut state, KeyCode::Enter);
    assert!(state.connect.is_some());
    state
}

#[test]
fn every_step_looks_as_designed_and_enter_goes_through_them() {
    let mut state = connected(Screen::Home);
    state.catalog.checked_at = Some(1);
    state.open_setup();
    assert_eq!(
        state.pending_actions,
        [UiAction::RerunDoctor],
        "keys are looked for at once"
    );
    shoot("setup_look", &mut state);
    press(&mut state, KeyCode::Enter);
    shoot("setup_provider", &mut state);
    shots::snapshot_screen("setup_provider", &mut state, 60, 18);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Up);
    press(&mut state, KeyCode::Up);
    press(&mut state, KeyCode::Enter);
    shoot("setup_model", &mut state);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "deepseek-v4.1-flash", "the newest is picked first");
    shoot("setup_permissions", &mut state);
    press(&mut state, KeyCode::Enter);
    shoot("setup_ready", &mut state);
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.onboarded), (Screen::Home, true));
    let saved = UiAction::Save(vec![
        Setting::Look(Look::Void),
        Setting::Mode(PermissionMode::Build),
        Setting::Model(state.view.model.clone()),
        Setting::Onboarded(true),
    ]);
    assert_eq!(state.pending_actions.last(), Some(&saved));
}

#[test]
fn the_first_run_ends_and_can_be_left_on_home() {
    let mut state = fresh(Screen::Onboarding);
    state.open_setup();
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.screen, state.onboarded), (Screen::Home, true));
    assert_eq!(
        state.pending_actions.last(),
        Some(&UiAction::Save(vec![Setting::Onboarded(true)]))
    );

    let mut state = fresh(Screen::Onboarding);
    state.open_setup();
    for _ in 0..3 {
        press(&mut state, KeyCode::Tab);
    }
    assert_eq!(
        step(&state),
        Step::Ready,
        "without a provider there is no model to pick"
    );
    let shown = text(&mut state);
    assert!(
        shown.contains("add one with /login") && shown.contains("pick one with /models"),
        "{shown}"
    );
    press(&mut state, KeyCode::Tab);
    assert_eq!(step(&state), Step::Ready, "the last step cannot be skipped");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Home);
    let model_saved = |action: &UiAction| matches!(action, UiAction::Save(all) if all.iter().any(|one| matches!(one, Setting::Model(_))));
    assert!(!state.pending_actions.iter().any(model_saved));
}

#[test]
fn a_look_is_tried_while_moving_and_kept_only_with_enter() {
    let mut state = connected(Screen::Home);
    state.open_setup();
    press(&mut state, KeyCode::Down);
    let area = Rect::new(0, 0, 80, 24);
    let ground = |state: &mut AppState| {
        let mut buf = Buffer::empty(area);
        ez_tui::screens::render(&mut buf, area, state);
        buf.cell((40, 12)).map(|cell| cell.bg)
    };
    assert_eq!(ground(&mut state), Some(Palette::for_look(Look::Paper).bg));
    assert_eq!(state.look, Look::Void);
    press(&mut state, KeyCode::Tab);
    assert_eq!(
        (state.look, ground(&mut state)),
        (Look::Void, Some(Palette::for_look(Look::Void).bg))
    );
    press(&mut state, KeyCode::Esc);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.look, Look::Paper);
}

#[test]
fn escape_goes_back_one_step_and_back_to_where_setup_was_opened() {
    let mut state = connected(Screen::Session);
    state.open_setup();
    for _ in 0..4 {
        press(&mut state, KeyCode::Enter);
    }
    for wanted in [Step::Permissions, Step::Model, Step::Provider, Step::Look] {
        press(&mut state, KeyCode::Esc);
        assert_eq!(step(&state), wanted);
    }
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);
}

#[test]
fn the_mode_without_a_sandbox_is_offered_only_to_whoever_has_it() {
    let mut state = connected(Screen::Home);
    state.open_setup_at(Step::Permissions);
    assert!(!text(&mut state).contains("Bypass"));
    state.default_mode = PermissionMode::Bypass;
    state.open_setup_at(Step::Permissions);
    assert!(text(&mut state).contains("› ● Bypass"));
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.default_mode, PermissionMode::Bypass);
}

#[test]
fn a_pasted_key_is_asked_about_at_once_and_saved_with_enter() {
    let mut state = at_the_key();
    handle_paste(&mut state, "a-made-up-secret-key-34-characters\n");
    assert!(text(&mut state).contains("Asking Anthropic"));
    let number = asked(&state).unwrap_or_default();
    state.key_checked(number, KeyCheck::Works);
    shoot("setup_key", &mut state);
    assert!(!text(&mut state).contains("sk-ant"));
    assert!(
        !saves_key(&state, "a-made-up-secret-key-34-characters"),
        "not before Enter"
    );
    press(&mut state, KeyCode::Enter);
    assert!(saves_key(&state, "a-made-up-secret-key-34-characters"));
    assert_eq!(
        (step(&state), state.pick.provider.as_deref()),
        (Step::Model, Some("anthropic"))
    );
    assert!(state.login_input.is_empty());
}

#[test]
fn a_refused_key_is_not_saved_and_a_late_answer_about_another_key_does_not_count() {
    let mut state = at_the_key();
    write(&mut state, "a-made-up-wrong-keys-34-characters");
    assert_eq!(asked(&state), None, "a key being typed is asked about with Enter");
    press(&mut state, KeyCode::Enter);
    let first = asked(&state).unwrap_or_default();
    state.key_checked(first, KeyCheck::Refused(401));
    shoot("setup_key_refused", &mut state);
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
    assert_eq!(step(&state), Step::Model);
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
fn an_empty_key_is_not_taken_the_page_about_keys_opens_and_tab_skips() {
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
    press(&mut state, KeyCode::Tab);
    assert!(state.connect.is_none());
    assert_eq!(
        (step(&state), state.pick.provider.as_deref()),
        (Step::Model, Some("opencode-go"))
    );
}

#[test]
fn typing_finds_any_provider_and_another_server_takes_name_address_and_key() {
    let mut state = connected(Screen::Home);
    state.open_setup_at(Step::Provider);
    write(&mut state, "mist");
    let shown = text(&mut state);
    assert!(
        shown.contains("Mistral") && shown.contains("1 found") && !shown.contains("OpenRouter"),
        "{shown}"
    );
    press(&mut state, KeyCode::Esc);
    press(&mut state, KeyCode::Up);
    for _ in 0..20 {
        press(&mut state, KeyCode::Down);
    }
    let _ = text(&mut state);
    press(&mut state, KeyCode::Enter);
    assert!(
        state.pick.all && text(&mut state).contains(" providers"),
        "the last row lists them all"
    );
    press(&mut state, KeyCode::Esc);
    assert!(!state.pick.all);

    write(&mut state, "nothing like it");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "lab-1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "https://models.example/v1");
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-9");
    shoot("setup_server", &mut state);
    press(&mut state, KeyCode::Enter);
    let address = state.pending_actions.iter().rev().find_map(|action| match action {
        UiAction::CheckKey { address, .. } => address.clone(),
        _ => None,
    });
    assert_eq!(address.as_deref(), Some("https://models.example/v1"));
    state.key_checked(asked(&state).unwrap_or_default(), KeyCheck::Open);
    assert!(saves_key(&state, "sk-9"));
    assert_eq!(step(&state), Step::Model);
    assert!(text(&mut state).contains("No models are listed here yet."));
    state.catalog.merge(vec![entry("lab-1", "swift-9")]);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, entry("lab-1", "swift-9").model_id());
}

#[test]
fn what_is_found_later_leaves_the_picked_row_picked() {
    let mut state = fresh(Screen::Home);
    state.open_setup_at(Step::Provider);
    state.checked(vec![ready("opencode-go", "configured")]);
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.pick.provider.as_deref(),
        Some("opencode-go"),
        "what is ready is offered first"
    );
    press(&mut state, KeyCode::Esc);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Down);
    assert!(text(&mut state).contains("› ○ OpenAI"));
    state.checked(vec![
        ready("opencode-go", "configured"),
        ready("deepseek", "configured"),
    ]);
    assert!(text(&mut state).contains("› ○ OpenAI"));
}

#[test]
fn keys_are_looked_for_again_when_the_first_list_of_providers_arrives() {
    let mut state = fresh(Screen::Models);
    let mut longer = state.catalog.clone();
    longer.merge_providers(vec![providers::provider("opencode-go", "OpenCode Go")]);
    state.take_catalog(longer.clone());
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);
    state.take_catalog(longer);
    assert_eq!(state.pending_actions.len(), 1, "the same list asks for nothing");
}

#[test]
fn an_answer_about_the_key_of_one_provider_is_not_taken_for_another() {
    let mut state = at_the_key();
    handle_paste(&mut state, "sk-one");
    let first = asked(&state).unwrap_or_default();
    press(&mut state, KeyCode::Esc);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    write(&mut state, "sk-two");
    press(&mut state, KeyCode::Enter);
    state.key_checked(first, KeyCheck::Works);
    assert!(!saves_key(&state, "sk-two"), "nobody has said anything about this one");
    state.key_checked(asked(&state).unwrap_or_default(), KeyCheck::Works);
    assert!(saves_key(&state, "sk-two"));
}

#[test]
fn a_look_at_the_help_or_the_picker_leaves_setup_at_its_step() {
    let mut state = connected(Screen::Home);
    state.open_setup_at(Step::Permissions);
    press(&mut state, KeyCode::F(1));
    assert_eq!(state.screen, Screen::Keys);
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Esc);
    assert_eq!(step(&state), Step::Permissions);
    press(&mut state, KeyCode::F(2));
    press(&mut state, KeyCode::Esc);
    assert_eq!(step(&state), Step::Permissions);
}

#[test]
fn setup_opened_over_itself_or_the_picker_ends_where_it_began() {
    let mut state = connected(Screen::Home);
    state.open_setup();
    state.open_screen(Screen::Palette);
    state.open_setup_at(Step::Ready);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Home);

    state.open_models();
    state.open_screen(Screen::Palette);
    state.open_setup_at(Step::Provider);
    press(&mut state, KeyCode::Enter);
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, &state.pick.provider), (Screen::Models, &None));
}
