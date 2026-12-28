//! The saved sessions on Home: which row is picked, and what a dialog over them picks.

use crossterm::event::{KeyCode, KeyEvent};
use ez_protocol::{ModelId, SavedSession};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, Screen};

mod frame;

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

fn saved(count: usize) -> Vec<SavedSession> {
    (0..count)
        .map(|n| SavedSession {
            id: format!("s-{n}"),
            title: format!("session {n}"),
            folder: "/work/checkout".to_owned(),
            model: "fake/scripted".to_owned(),
            turns: 1,
            active_at: 0,
        })
        .collect()
}

#[test]
fn the_palette_over_home_can_go_past_the_number_of_sessions() {
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.sessions = saved(1);
    state.run_command(CommandId::Help);
    for _ in 0..3 {
        handle_key(&mut state, KeyEvent::from(KeyCode::Down));
        let _ = frame::rows(&mut state, 120, 40);
    }
    assert_eq!((state.screen, state.selected), (Screen::Help, 3));
}

#[test]
fn home_down_stops_at_the_last_visible_row() {
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.sessions = saved(10);
    let _ = frame::rows(&mut state, 120, 40);
    let shown = state.home_rows;
    assert_eq!(shown, 6);
    for _ in 0..20 {
        handle_key(&mut state, KeyEvent::from(KeyCode::Down));
    }
    assert_eq!(state.selected, shown - 1);
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains(&format!("session {}", shown - 1)));
    assert!(
        state
            .hits
            .iter()
            .any(|hit| hit.target == format!("home:session:s-{}", shown - 1))
    );
    assert!(!state.hits.iter().any(|hit| hit.target == "home:session:s-6"));
}

#[test]
fn home_clamps_the_picked_row_when_the_list_or_window_shrinks() {
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.sessions = saved(10);
    let _ = frame::rows(&mut state, 120, 40);
    for _ in 0..20 {
        handle_key(&mut state, KeyEvent::from(KeyCode::Down));
    }
    assert_eq!(state.selected, 5);

    state.sessions.truncate(2);
    let _ = frame::rows(&mut state, 120, 40);
    assert_eq!(state.home_rows, 2);
    assert_eq!(state.selected, 1);

    state.sessions = saved(10);
    let _ = frame::rows(&mut state, 120, 40);
    for _ in 0..20 {
        handle_key(&mut state, KeyEvent::from(KeyCode::Down));
    }
    assert_eq!(state.selected, 5);
    let _ = frame::rows(&mut state, 120, 24);
    assert!(state.home_rows > 0 && state.home_rows < 6);
    assert_eq!(state.selected, state.home_rows - 1);
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert_eq!(state.screen, Screen::Session);
    assert_eq!(
        state.view.id,
        format!("s-{}", state.home_rows - 1),
        "enter opens the row shown as picked"
    );
}

#[test]
fn a_search_among_the_sessions_does_not_change_what_home_opens() {
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.sessions = saved(3);
    state.run_command(CommandId::Sessions);
    state.query = "session 2".to_owned();
    state.open_screen(Screen::Home);
    let _ = frame::rows(&mut state, 120, 40);
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert_eq!(state.view.id, "s-0");
}

#[test]
fn a_key_that_is_half_typed_is_gone_when_another_screen_opens() {
    let mut state = AppState::new(Screen::Home, "~/checkout", model());
    state.run_command(CommandId::Login);
    handle_key(&mut state, KeyEvent::from(KeyCode::Enter));
    assert!(state.connect.is_some());
    state.login_input = "half a key".to_owned();
    state.open_session("s-1");
    assert!(state.login_input.is_empty() && state.connect.is_none());
}
