//! Settings style-choice behaviour test.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{Look, MemberState, ModelId, StyleChoices, UiAction};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen};
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

fn sample_state(screen: Screen) -> AppState {
    let mut state = AppState::new(
        screen,
        "~/checkout",
        ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
    );
    state.look = Look::Void;
    state.view.member_state = MemberState::Thinking;
    state.styles = StyleChoices::default();
    state
}

#[test]
fn settings_style_choice_changes_state_and_queues_save() {
    let mut state = sample_state(Screen::Settings);
    state.selected = ez_tui::preferences::PREFERENCES.len();
    let before = state.styles.tabs;
    handle_key(&mut state, KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_ne!(state.styles.tabs, before);
    assert!(state.pending_actions.iter().any(|action| matches!(
        action,
        UiAction::Save(settings) if settings == &[ez_protocol::Setting::Styles(StyleChoices { tabs: state.styles.tabs, ..state.styles.clone() })]
    )));
    state.styles.tabs = ez_protocol::TabsStyle::Numbers;
    let mut buf = TestBackend::new(120, 40).buffer().clone();
    render(&mut buf, Rect::new(0, 0, 120, 40), &mut state);
    let target = state
        .hits
        .iter()
        .find(|hit| hit.target == format!("setting:{}", ez_tui::preferences::PREFERENCES.len()))
        .map(|hit| (hit.rect.x, hit.rect.y));
    assert!(target.is_some(), "style hit target is registered");
    if let Some(target) = target {
        handle_mouse(
            &mut state,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: target.0,
                row: target.1,
                modifiers: KeyModifiers::NONE,
            },
        );
    }
    assert_eq!(state.styles.tabs, ez_protocol::TabsStyle::Boxes);
    assert!(state.pending_actions.iter().any(|action| matches!(
        action,
        UiAction::Save(settings) if settings == &[ez_protocol::Setting::Styles(StyleChoices { tabs: ez_protocol::TabsStyle::Boxes, ..state.styles.clone() })]
    )));
}
