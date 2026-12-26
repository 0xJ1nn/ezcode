//! Setup and the model picker draw in windows of every size.

use crossterm::event::KeyCode;
use ez_models::KeyCheck;
use ez_tui::input::handle_paste;
use ez_tui::store::Screen;
use ez_tui::store::setup::Step;
use providers::{connected, press, write};

mod frame;
mod providers;

#[test]
fn every_step_draws_in_every_window() {
    let mut key = connected(Screen::Home);
    key.open_setup_at(Step::Provider);
    write(&mut key, "anthropic");
    press(&mut key, KeyCode::Enter);
    handle_paste(&mut key, "sk-1");
    let number = key.connect.as_ref().map(|form| form.check);
    assert!(number.is_some(), "its key is asked for");
    key.key_checked(
        number.unwrap_or_default(),
        KeyCheck::Unknown("no connection ".repeat(9)),
    );
    let mut server = connected(Screen::Home);
    server.open_setup_at(Step::Provider);
    write(&mut server, "none of these");
    press(&mut server, KeyCode::Enter);
    let mut states = vec![key, server];
    for step in Step::ALL {
        let mut state = connected(Screen::Home);
        state.pick.provider = Some("opencode-go".to_owned());
        state.open_setup_at(step);
        state.pick.provider = Some("opencode-go".to_owned());
        states.push(state);
    }
    let mut picker = connected(Screen::Home);
    picker.open_models();
    press(&mut picker, KeyCode::Enter);
    states.push(picker);
    for state in &mut states {
        for width in [1, 19, 20, 30, 51, 76, 99, 100, 101, 240] {
            for height in [1, 7, 8, 9, 12, 17, 24, 33, 34, 35, 70] {
                let _ = frame::rows(state, width, height);
            }
        }
    }
}

#[test]
fn the_answers_are_there_in_a_small_window_too() {
    let answers = [
        (Step::Look, "ez dark"),
        (Step::Provider, "OpenCode Go"),
        (Step::Permissions, "Build"),
        (Step::Ready, "look"),
    ];
    for (step, answer) in answers {
        let mut state = connected(Screen::Home);
        state.open_setup_at(step);
        let shown = frame::rows(&mut state, 40, 12).join("\n");
        assert!(shown.contains(answer), "{step:?} shows\n{shown}");
    }
}

#[test]
fn the_picker_shows_what_is_picked_in_the_smallest_window() {
    let mut state = connected(Screen::Home);
    state.open_models();
    for (width, height) in [(20, 8), (24, 11), (40, 12), (60, 15), (60, 16)] {
        let shown = frame::rows(&mut state, width, height).join("\n");
        assert!(shown.contains("› ✓ OpenCod"), "{width}x{height} shows\n{shown}");
    }
}
