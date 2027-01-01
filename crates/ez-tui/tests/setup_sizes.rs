//! Setup and the model picker draw in windows of every size.

use ez_protocol::KeyCheck;
use ez_tui::input::handle_paste;
use ez_tui::store::{Screen, SetupRow};
use providers::{connected, open_form};

mod frame;
mod providers;

#[test]
fn every_page_draws_in_every_window() {
    let mut key = connected(Screen::Home);
    open_form(&mut key, "anthropic");
    handle_paste(&mut key, "sk-1");
    let number = key.connect.as_ref().map(|form| form.check);
    assert!(number.is_some(), "its key is asked for");
    key.key_checked(
        number.unwrap_or_default(),
        KeyCheck::Unknown("no connection ".repeat(9)),
    );
    let mut server = connected(Screen::Home);
    open_form(&mut server, "another server");
    let mut states = vec![key, server];
    let rows = [SetupRow::Look, SetupRow::Model, SetupRow::Permissions, SetupRow::Start];
    for row in rows {
        let mut state = connected(Screen::Home);
        state.open_setup_at(row);
        states.push(state);
    }
    let mut picker = connected(Screen::Home);
    picker.open_models();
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
    let mut state = connected(Screen::Home);
    state.open_setup();
    let shown = frame::rows(&mut state, 40, 14).join("\n");
    for answer in ["ez dark", "pick one, or add a key", "Build", "Start"] {
        assert!(shown.contains(answer), "{answer} is missing\n{shown}");
    }
}

#[test]
fn the_picker_shows_what_is_picked_in_the_smallest_window() {
    let mut state = connected(Screen::Home);
    state.open_models();
    for (width, height) in [(20, 8), (24, 11), (40, 12), (60, 15), (60, 16)] {
        let shown = frame::rows(&mut state, width, height).join("\n");
        assert!(shown.contains("›   DeepSee"), "{width}x{height} shows\n{shown}");
    }
}
