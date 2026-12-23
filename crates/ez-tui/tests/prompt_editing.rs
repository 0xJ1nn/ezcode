//! Editing the prompt: cursor, paste, history and characters wider than a byte.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::ModelId;
use ez_tui::input::{handle_key, handle_paste};
use ez_tui::store::{AppState, Screen, SessionAction, UiAction};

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
