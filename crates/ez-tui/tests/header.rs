//! Header badges: separate click areas, plain error wording and where a click leads.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::PermissionMode;
use ez_protocol::{Event, MemberState, ModelId};
use ez_tui::input::handle_mouse;
use ez_tui::store::{AppState, Screen, SessionView, TranscriptItem};
use ratatui::layout::Rect;

mod frame;

fn model() -> ModelId {
    ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    }
}

fn session() -> AppState {
    let mut state = AppState::new(Screen::Session, "~/checkout", model());
    state.view.id = "s-1".to_owned();
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "add billing webhooks".to_owned(),
        images: Vec::new(),
    });
    state
}

fn add_needs_you(state: &mut AppState) {
    let mut other = SessionView::with_id("s-2".to_owned(), "~/checkout", model(), PermissionMode::Build);
    other.title = "docs for webhooks".to_owned();
    other.member_state = MemberState::NeedsYou;
    other.transcript.push(TranscriptItem::note("waiting"));
    state.open_tab(other);
    state.show_tab(0);
    state.screen = Screen::Session;
}

fn hit(state: &AppState, target: &str) -> Option<Rect> {
    state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == target)
        .map(|hit| hit.rect)
}

fn require_hit(state: &AppState, target: &str) -> Rect {
    let found = hit(state, target);
    assert!(found.is_some(), "missing click area for {target}");
    found.unwrap_or_default()
}

fn text_at(row: &str, rect: Rect) -> String {
    row.chars()
        .skip(usize::from(rect.x))
        .take(usize::from(rect.width))
        .collect()
}

fn click_at(state: &mut AppState, rect: Rect) {
    handle_mouse(
        state,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x + rect.width / 2,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        },
    );
}

#[test]
fn the_header_error_and_needs_you_have_their_own_areas_and_say_error() {
    let mut state = session();
    state.apply_event(Event::SessionError {
        session_id: "s-1".to_owned(),
        message: "the server stopped mid-reply".to_owned(),
        retryable: true,
        retry_after_ms: None,
    });
    add_needs_you(&mut state);
    let rows = frame::rows(&mut state, 120, 40);
    let top = &rows[0];
    assert!(!rows.join("\n").contains("provider error"), "{top}");
    assert!(top.contains("✗ error"), "{top}");
    let error = require_hit(&state, "key:latest");
    let needs = require_hit(&state, "header:needs");
    assert_eq!(text_at(top, error), " ✗ error ");
    assert_eq!(text_at(top, needs), " ● 1 needs you ");
    assert!(hit(&state, "models:login").is_none());
    assert!(error.right() < needs.x, "{error:?} and {needs:?} must not overlap");
    click_at(&mut state, error);
    assert_eq!(state.screen, Screen::Session, "no missing-key marker means no login");

    state.screen = Screen::Settings;
    frame::rows(&mut state, 120, 40);
    let error = require_hit(&state, "key:latest");
    click_at(&mut state, error);
    assert_eq!(state.screen, Screen::Session, "the error is in the conversation");
}

#[test]
fn a_missing_key_error_leads_to_login_from_the_header() {
    let mut state = session();
    state.screen = Screen::Settings;
    state.needs_key("s-1".to_owned(), "anthropic", "No API key for `anthropic`.".to_owned());
    state.screen = Screen::Session;
    add_needs_you(&mut state);
    let rows = frame::rows(&mut state, 120, 40);
    let top = &rows[0];
    let error = require_hit(&state, "models:login");
    let needs = require_hit(&state, "header:needs");
    assert_eq!(text_at(top, error), " ✗ error ");
    assert_eq!(text_at(top, needs), " ● 1 needs you ");
    assert!(error.right() < needs.x, "{error:?} and {needs:?} must not overlap");
    click_at(&mut state, error);
    assert_eq!(state.screen, Screen::Login);
}

#[test]
fn a_generic_error_with_a_key_message_does_not_guess_from_text() {
    let mut state = session();
    state.screen = Screen::Settings;
    state.needs_key("s-1".to_owned(), "anthropic", "No API key for `anthropic`.".to_owned());
    state.apply_event(Event::SessionError {
        session_id: "s-1".to_owned(),
        message: "the anthropic key was refused (401); check your key with /login".to_owned(),
        retryable: false,
        retry_after_ms: None,
    });
    assert!(
        !state.view.key_error,
        "a generic session error has no missing-key marker"
    );
    state.screen = Screen::Session;
    let rows = frame::rows(&mut state, 120, 40);
    let top = &rows[0];
    let error = require_hit(&state, "key:latest");
    assert_eq!(text_at(top, error), " ✗ error ");
    assert!(hit(&state, "models:login").is_none());
    click_at(&mut state, error);
    assert_eq!(
        state.screen,
        Screen::Session,
        "the message text must not route to login"
    );
}
