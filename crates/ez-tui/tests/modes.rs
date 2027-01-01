//! The mode control: its menu, its keys, and what Auto does to an open question.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::question;
use ez_protocol::{BarStyle, ModelId, PendingApproval, PermissionMode, SessionAction, UiAction};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen, TranscriptItem};
use serde_json::Value;

mod frame;
mod shots;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.view.transcript.push(TranscriptItem::note("ready"));
    state
}

fn set(mode: PermissionMode) -> UiAction {
    UiAction::Session("s-1".to_owned(), SessionAction::SetMode(mode))
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn click(state: &mut AppState, target: &str) {
    let spot = state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == target)
        .map(|hit| hit.rect);
    assert!(spot.is_some(), "{target} can be clicked");
    let Some(spot) = spot else { return };
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: spot.x + 1,
        row: spot.y,
        modifiers: KeyModifiers::NONE,
    };
    handle_mouse(state, event);
}

#[test]
fn the_menu_opens_from_the_bar_and_picks_with_a_click() {
    let mut state = session();
    shots::snapshot_screen("mode_closed", &mut state, 100, 24);
    click(&mut state, "bar:mode");
    shots::snapshot_screen("mode_menu", &mut state, 100, 24);
    click(&mut state, "mode:3");
    assert_eq!(state.pending_actions, [set(PermissionMode::Auto)]);
    assert!(state.mode_menu.is_none());
}

#[test]
fn home_shows_the_mode_and_opens_its_menu_just_above_it() {
    let mut state = session();
    state.screen = Screen::Home;
    state.view.mode = PermissionMode::Bypass;
    for (style, name) in [(BarStyle::Prompt, "prompt"), (BarStyle::Chips, "chips")] {
        state.styles.bar = style;
        state.mode_menu = None;
        shots::snapshot_screen(&format!("mode_home_{name}"), &mut state, 100, 30);
        click(&mut state, "bar:mode");
        shots::snapshot_screen(&format!("mode_home_{name}_menu"), &mut state, 100, 30);
        let row = |target: &str| {
            state
                .hits
                .iter()
                .rev()
                .find(|hit| hit.target == target)
                .map(|hit| hit.rect.y)
        };
        assert_eq!(row("mode:4").map(|y| y + 2), row("bar:mode"));
    }
}

#[test]
fn arrows_and_enter_pick_and_escape_changes_nothing() {
    let mut state = session();
    state.mode_menu = Some(2);
    press(&mut state, KeyCode::Up);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.pending_actions, [set(PermissionMode::Ask)]);
    state.mode_menu = Some(2);
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.mode_menu, state.view.mode), (None, PermissionMode::Ask));
    state.mode_menu = Some(2);
    press(&mut state, KeyCode::Char('h'));
    assert_eq!((state.mode_menu, state.view.input.as_str()), (None, "h"));
}

#[test]
fn shift_tab_goes_through_every_mode_and_slash_names_one() {
    let mut state = session();
    let mut seen = Vec::new();
    for _ in 0..5 {
        press(&mut state, KeyCode::BackTab);
        seen.push(state.view.mode);
    }
    let (auto, bypass) = (PermissionMode::Auto, PermissionMode::Bypass);
    let (plan, ask) = (PermissionMode::Plan, PermissionMode::Ask);
    assert_eq!(seen, [auto, bypass, plan, ask, PermissionMode::Build]);
    for ch in "/auto".chars() {
        press(&mut state, KeyCode::Char(ch));
    }
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.mode, PermissionMode::Auto);
}

#[test]
fn a_change_of_mode_takes_an_open_question_away() {
    let mut state = session();
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: question("shell", "npm test", &Value::Null, false),
        open: false,
    });
    state.set_mode(PermissionMode::Auto);
    assert!(state.view.pending_approval.is_none());
}

#[test]
fn a_new_session_starts_in_the_mode_of_the_config() {
    let mut state = session();
    state.set_mode(PermissionMode::Auto);
    state.new_session();
    assert_eq!(state.view.mode, PermissionMode::Build);
}

#[test]
fn effort_starts_at_medium_and_says_what_the_model_makes_of_it() {
    let model = ez_protocol::ModelId {
        provider: "deepseek".to_owned(),
        id: "deepseek-v4-pro".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    assert_eq!(state.effort, ez_protocol::Effort::Medium);
    let listed = r#"{"deepseek":{"models":{"deepseek-v4-pro":{"reasoning_options":[{"type":"effort","values":["low","high","max"]}]}}}}"#;
    state
        .catalog
        .merge(ez_models::parse_models_dev_json(listed).unwrap_or_default());
    state.run_command(ez_tui::commands::CommandId::Effort);
    assert_eq!(state.effort, ez_protocol::Effort::High);
    assert_eq!(state.toast, Some(("effort: high".to_owned(), None, false)));
    let saved = ez_protocol::UiAction::Save(vec![ez_protocol::Setting::Effort(ez_protocol::Effort::High)]);
    assert!(state.pending_actions.contains(&saved));
    state.run_command(ez_tui::commands::CommandId::Effort);
    let sub = state.toast.as_ref().and_then(|toast| toast.1.clone());
    assert_eq!(sub.as_deref(), Some("deepseek-v4-pro thinks at max"));
}

#[test]
fn effort_on_a_toggle_only_model_goes_between_off_and_the_default() {
    let mut state = session();
    state.catalog.merge(vec![ez_protocol::ModelEntry {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
        label: "Scripted".to_owned(),
        address: None,
        format: None,
        context_window: 1_000,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: ez_protocol::Thinks {
            levels: Vec::new(),
            can_stop: true,
            budget: false,
        },
        released: None,
    }]);
    state.effort = ez_protocol::Effort::Off;
    state.run_command(ez_tui::commands::CommandId::Effort);
    assert_eq!(state.effort, ez_protocol::Effort::Medium);
    assert_eq!(
        state.pending_actions,
        [UiAction::Save(vec![ez_protocol::Setting::Effort(
            ez_protocol::Effort::Medium
        )])]
    );
    state.pending_actions.clear();
    state.run_command(ez_tui::commands::CommandId::Effort);
    assert_eq!(state.effort, ez_protocol::Effort::Off);
    assert_eq!(
        state.pending_actions,
        [UiAction::Save(vec![ez_protocol::Setting::Effort(
            ez_protocol::Effort::Off
        )])]
    );
    state.effort = ez_protocol::Effort::Low;
    state.run_command(ez_tui::commands::CommandId::Effort);
    assert_eq!(state.effort, ez_protocol::Effort::Off);
}
