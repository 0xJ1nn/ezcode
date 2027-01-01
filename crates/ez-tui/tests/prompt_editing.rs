//! Editing the prompt: cursor, paste, history and characters wider than a byte.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::{ModelId, SessionAction, UiAction};
use ez_tui::input::{handle_key, handle_paste};
use ez_tui::store::{AppState, Screen};

fn state() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "fake".to_owned(),
    };
    AppState::new(Screen::Session, "~/demo", model)
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn ctrl(state: &mut AppState, ch: char) {
    handle_key(state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL));
}

fn type_text(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        press(state, KeyCode::Char(ch));
    }
}

#[test]
fn typing_and_deleting_happen_at_the_cursor() {
    let mut state = state();
    type_text(&mut state, "naïve 日本");
    press(&mut state, KeyCode::Left);
    press(&mut state, KeyCode::Backspace);
    assert_eq!(state.view.input, "naïve 本");
    press(&mut state, KeyCode::Home);
    press(&mut state, KeyCode::Delete);
    type_text(&mut state, "N");
    assert_eq!(state.view.input, "Naïve 本");
    press(&mut state, KeyCode::End);
    type_text(&mut state, "!");
    assert_eq!(state.view.input, "Naïve 本!");
}

#[test]
fn shift_enter_and_ctrl_j_add_a_line_without_sending() {
    let mut state = state();
    type_text(&mut state, "first");
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
    type_text(&mut state, "second");
    ctrl(&mut state, 'j');
    type_text(&mut state, "third");
    assert_eq!(state.view.input, "first\nsecond\nthird");
    assert!(state.pending_actions.is_empty());
}

#[test]
fn shell_keys_move_and_clear() {
    let mut state = state();
    type_text(&mut state, "fix the bug");
    ctrl(&mut state, 'w');
    assert_eq!(state.view.input, "fix the ");
    ctrl(&mut state, 'a');
    type_text(&mut state, "> ");
    assert_eq!(state.view.input, "> fix the ");
    ctrl(&mut state, 'u');
    assert!(state.view.input.is_empty());
    assert_eq!(state.view.input_cursor, 0);
}

#[test]
fn a_paste_keeps_its_lines_and_does_not_send() {
    let mut state = state();
    type_text(&mut state, "log: ");
    handle_paste(&mut state, "one\r\ntwo");
    assert_eq!(state.view.input, "log: one\ntwo");
    assert!(state.pending_actions.is_empty());
}

#[test]
fn a_dropped_image_becomes_a_mention_and_other_paths_stay_text() {
    let dir = std::env::temp_dir().join(format!("ez dropped {}", std::process::id()));
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let file = |name: &str| {
        let path = dir.join(name);
        assert!(std::fs::write(&path, "").is_ok());
        path.display().to_string()
    };
    let (image, code) = (file("a b.png"), file("a.rs"));
    let escaped = image.replace(' ', "\\ ");
    let pasted = |text: &str| {
        let mut state = state();
        handle_paste(&mut state, text);
        state.view.input
    };
    assert_eq!(pasted(&format!("{escaped} ")), format!("@{escaped} "));
    assert_eq!(pasted(&image), format!("@{escaped} "));
    assert_eq!(pasted(&format!("'{image}'")), format!("@{escaped} "));
    assert_eq!(
        pasted(&format!("{escaped} {escaped}")),
        format!("@{escaped} @{escaped} ")
    );
    assert_eq!(pasted(&code), code);
    assert_eq!(pasted("/not/there.png"), "/not/there.png");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ctrl_v_asks_for_the_image_on_the_clipboard() {
    let mut state = state();
    ctrl(&mut state, 'v');
    assert_eq!(state.pending_actions, [UiAction::PasteImage]);
}

#[test]
fn up_and_down_walk_through_earlier_prompts() {
    let mut state = state();
    for prompt in ["first", "second"] {
        type_text(&mut state, prompt);
        press(&mut state, KeyCode::Enter);
    }
    assert!(matches!(&state.pending_actions[0], UiAction::Session(_, SessionAction::Prompt(text)) if text == "first"));
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Down);
    assert!(state.view.input.is_empty());
}

#[test]
fn history_recall_keeps_the_unsent_draft() {
    let mut state = state();
    for prompt in ["first", "second"] {
        type_text(&mut state, prompt);
        press(&mut state, KeyCode::Enter);
    }
    type_text(&mut state, "unsent draft");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "second");
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "unsent draft");
    assert_eq!(state.view.history_idx, None);
}

#[test]
fn editing_or_sending_a_recalled_prompt_ends_the_recall() {
    let mut state = state();
    type_text(&mut state, "first");
    press(&mut state, KeyCode::Enter);
    type_text(&mut state, "draft");

    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    type_text(&mut state, "!");
    assert_eq!(state.view.history_idx, None);
    assert_eq!(state.view.history_draft, None);
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "first!");

    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.history_idx, None);
    assert_eq!(state.view.history_draft, None);
    assert!(state.view.input.is_empty());
}

#[test]
fn picking_a_file_in_a_recalled_prompt_ends_the_recall() {
    let mut state = state();
    type_text(&mut state, "read @lib");
    press(&mut state, KeyCode::Enter);
    state.view.project_files = vec!["src/lib.rs".to_owned()];
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "read @lib");
    press(&mut state, KeyCode::Tab);
    assert_eq!(state.view.input, "read @src/lib.rs ");
    assert_eq!(state.view.history_idx, None);
}

#[test]
fn deleting_a_word_with_nothing_to_delete_keeps_the_recall() {
    let mut state = state();
    type_text(&mut state, "first");
    press(&mut state, KeyCode::Enter);
    type_text(&mut state, "draft");

    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Home);
    ctrl(&mut state, 'w');
    assert_eq!(state.view.input, "first");
    assert_eq!(state.view.history_idx, Some(0));
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "draft");
}

#[test]
fn history_recall_keeps_the_draft_for_the_host() {
    let mut state = state();
    type_text(&mut state, "first");
    press(&mut state, KeyCode::Enter);
    type_text(&mut state, "unsent draft");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");

    state.keep_drafts();
    assert!(
        state
            .pending_actions
            .contains(&UiAction::Draft(state.view.id.clone(), "unsent draft".to_owned()))
    );
}

#[test]
fn history_recall_belongs_to_the_session_in_the_tab() {
    let mut state = state();
    type_text(&mut state, "first");
    press(&mut state, KeyCode::Enter);
    type_text(&mut state, "draft in a");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    let first_tab = state.view.id.clone();

    state.new_session();
    type_text(&mut state, "draft in b");
    press(&mut state, KeyCode::Up);
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "draft in b");

    state.show_tab(0);
    assert_eq!(state.view.id, first_tab);
    assert_eq!(state.view.history_idx, Some(0));
    assert_eq!(state.view.input, "first");
    press(&mut state, KeyCode::Down);
    assert_eq!(state.view.input, "draft in a");
}
