//! Setup: one page on which every choice counts as soon as it is made.

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{Look, PermissionMode, Setting, UiAction};
use ez_tui::input::handle_mouse;
use ez_tui::store::{AppState, Screen, SetupRow};
use ez_tui::theme::Palette;
use providers::{connected, fresh, press, write};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

mod frame;
mod providers;
mod shots;

fn text(state: &mut AppState) -> String {
    frame::rows(state, 120, 36).join("\n")
}

fn row(state: &AppState) -> SetupRow {
    assert_eq!(state.screen, Screen::Onboarding);
    state.setup_row
}

fn click(state: &mut AppState, target: &str) {
    let _ = text(state);
    let spot = state.hits.iter().rev().find(|hit| hit.target == target);
    let spot = spot.map(|hit| hit.rect);
    assert!(spot.is_some(), "{target} can be clicked");
    let spot = spot.unwrap_or_default();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: spot.x,
        row: spot.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    handle_mouse(state, event);
}

#[test]
fn everything_is_on_one_page_and_enter_goes_through_it() {
    let mut state = connected(Screen::Home);
    state.open_setup();
    assert_eq!(
        state.pending_actions,
        [UiAction::RerunDoctor],
        "keys are looked for at once"
    );
    for (width, height) in [(120, 36), (80, 24), (60, 18)] {
        shots::snapshot_screen("setup", &mut state, width, height);
    }
    press(&mut state, KeyCode::Enter);
    assert_eq!(row(&state), SetupRow::Model);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Models);
    shots::snapshot_screen("setup_model", &mut state, 120, 36);
    press(&mut state, KeyCode::Enter);
    assert_eq!(row(&state), SetupRow::Model, "back where the list was opened");
    assert_eq!(state.view.model.id, "deepseek-v4.1-flash", "the newest is picked first");
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    assert_eq!(row(&state), SetupRow::Start);
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.onboarded), (Screen::Home, true));
    let saved = UiAction::Save(vec![Setting::Onboarded(true)]);
    assert_eq!(state.pending_actions.last(), Some(&saved));
}

#[test]
fn the_first_run_can_be_left_at_once() {
    let mut state = fresh(Screen::Onboarding);
    state.open_setup();
    let shown = text(&mut state);
    assert!(shown.contains("pick one, or add a key"), "{shown}");
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.screen, state.onboarded), (Screen::Home, true));
    let saved = UiAction::Save(vec![Setting::Onboarded(true)]);
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor, saved]);
}

#[test]
fn setup_for_an_editor_ends_the_program_with_it() {
    let mut state = fresh(Screen::Onboarding);
    state.is_for_setup = true;
    state.open_setup();
    assert!(!state.should_quit);
    press(&mut state, KeyCode::Esc);
    assert!(state.should_quit && state.onboarded);
}

#[test]
fn a_choice_counts_as_soon_as_it_is_made() {
    let mut state = connected(Screen::Home);
    state.open_setup();
    press(&mut state, KeyCode::Right);
    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
    let area = buf.area;
    ez_tui::screens::render(&mut buf, area, &mut state);
    let ground = buf.cell((40, 22)).map(|cell| cell.bg);
    assert_eq!(ground, Some(Palette::for_look(Look::Paper).bg));
    let saved = UiAction::Save(vec![Setting::Look(Look::Paper)]);
    assert_eq!(state.pending_actions.last(), Some(&saved));
    press(&mut state, KeyCode::Left);
    assert_eq!(state.look, Look::Void);

    click(&mut state, "setup:mode:0");
    assert_eq!(
        (row(&state), state.default_mode, state.view.mode),
        (SetupRow::Permissions, PermissionMode::Ask, PermissionMode::Ask)
    );
    let saved = UiAction::Save(vec![Setting::Mode(PermissionMode::Ask)]);
    assert_eq!(state.pending_actions.last(), Some(&saved));
    click(&mut state, "setup:start");
    assert_eq!(state.screen, Screen::Home);
}

#[test]
fn the_mode_without_a_sandbox_is_offered_only_to_whoever_has_it() {
    let mut state = connected(Screen::Home);
    state.open_setup_at(SetupRow::Permissions);
    assert!(!text(&mut state).contains("Bypass"));
    state.default_mode = PermissionMode::Bypass;
    state.open_setup_at(SetupRow::Permissions);
    assert!(text(&mut state).contains(" Bypass "));
}

#[test]
fn a_look_at_the_help_or_the_models_comes_back_to_the_same_question() {
    let mut state = connected(Screen::Home);
    state.open_setup_at(SetupRow::Permissions);
    press(&mut state, KeyCode::F(1));
    assert_eq!(state.screen, Screen::Help);
    press(&mut state, KeyCode::Esc);
    assert_eq!(row(&state), SetupRow::Permissions);
    press(&mut state, KeyCode::F(2));
    assert_eq!(state.screen, Screen::Models);
    press(&mut state, KeyCode::Esc);
    assert_eq!(row(&state), SetupRow::Permissions);
}

#[test]
fn setup_ends_where_it_was_opened_even_over_itself() {
    let mut state = connected(Screen::Session);
    state.open_setup();
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);

    let mut state = connected(Screen::Home);
    state.open_setup();
    state.open_screen(Screen::Help);
    state.open_setup_at(SetupRow::Start);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Home);

    state.open_models();
    state.open_screen(Screen::Help);
    state.open_setup_at(SetupRow::Start);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Models);
}

#[test]
fn typing_in_setup_changes_nothing() {
    let mut state = connected(Screen::Home);
    state.open_setup();
    write(&mut state, "hello");
    assert_eq!((row(&state), state.view.input.as_str()), (SetupRow::Look, ""));
}
