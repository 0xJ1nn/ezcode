//! Quitting asks what to do with sessions that are running, and does that.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::Look;
use ez_protocol::{MemberState, ModelId};
use ez_tui::commands::CommandId;
use ez_tui::input::{handle_key, handle_mouse, handle_paste};
use ez_tui::screens::recap::format_exit_recap;
use ez_tui::store::{AppState, Leaving, Screen, SessionAction, SessionView, TranscriptItem, UiAction};

mod frame;
mod shots;

fn view(id: &str, title: &str, state: MemberState) -> SessionView {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut view = SessionView::with_id(id.to_owned(), "~/checkout", model, ez_core::PermissionMode::Build);
    view.title = title.to_owned();
    view.member_state = state;
    view.transcript.push(TranscriptItem::User {
        id: "m-1".to_owned(),
        at: String::new(),
        text: title.to_owned(),
        steer: false,
    });
    view
}

/// Two sessions at work, one of them with a queue, and one that rests.
fn working() -> AppState {
    let first = view("s-1", "billing webhooks", MemberState::Tool);
    let mut state = AppState::new(Screen::Session, "~/checkout", first.model.clone());
    state.background = true;
    state.open_tab(first);
    state.open_tab(view("s-2", "docs for webhooks", MemberState::NeedsYou));
    state.open_tab(view("s-3", "fix flaky test", MemberState::Idle));
    if let Some(first) = state.session_mut("s-1") {
        first.queued = vec!["then the docs".to_owned(), "and the changelog".to_owned()];
    }
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

#[test]
fn it_shows_what_is_running_and_what_can_be_done() {
    let mut state = working();
    state.run_command(CommandId::Quit);
    assert!(!state.should_quit);
    for (width, height) in [(160, 48), (120, 40), (80, 24)] {
        shots::snapshot_screen("quit", &mut state, width, height);
    }
    state.background = false;
    shots::snapshot_screen("quit_no_server", &mut state, 120, 40);
    for id in ["s-1", "s-2"] {
        if let Some(view) = state.session_mut(id) {
            view.member_state = MemberState::Idle;
        }
    }
    shots::snapshot_screen("quit_finished", &mut state, 80, 24);
}

#[test]
fn more_sessions_than_fit_are_counted() {
    let mut state = working();
    for index in 0..30 {
        state.open_tab(view(&format!("x-{index}"), "one more", MemberState::Tool));
    }
    state.run_command(CommandId::Quit);
    let text = frame::rows(&mut state, 80, 24).join("\n");
    assert!(text.contains("32 sessions are still running."), "{text}");
    assert!(text.contains("and 21 more") && text.contains("stay in ez"), "{text}");
}

#[test]
fn nothing_is_asked_when_nothing_runs() {
    let rests = view("s-1", "billing webhooks", MemberState::Idle);
    let mut state = AppState::new(Screen::Session, "~/checkout", rests.model.clone());
    state.open_tab(rests);
    state.run_command(CommandId::Quit);
    assert!(state.should_quit);
    assert!(format_exit_recap(&state).starts_with("›ez session ended · billing webhooks"));
}

#[test]
fn kept_sessions_are_left_alone_and_the_shell_says_where_they_are() {
    let mut state = working();
    state.run_command(CommandId::Quit);
    press(&mut state, KeyCode::Enter);
    assert!(state.should_quit && state.pending_actions.is_empty());
    let recap = format_exit_recap(&state);
    assert!(recap.starts_with("›ez session ended · fix flaky test"), "{recap}");
    assert!(recap.contains("  running   2 sessions in background\n"), "{recap}");

    let mut state = working();
    state.show_tab(0);
    state.run_command(CommandId::Quit);
    press(&mut state, KeyCode::Enter);
    let recap = format_exit_recap(&state);
    assert!(
        recap.starts_with("›ez session running in background · billing webhooks"),
        "{recap}"
    );
}

#[test]
fn stop_and_quit_stops_each_running_session_and_keeps_what_was_queued() {
    let mut state = working();
    if let Some(first) = state.session_mut("s-1") {
        first.input = "half a sent".to_owned();
    }
    state.run_command(CommandId::Quit);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    state.keep_drafts();
    let session = |id: &str| UiAction::Session(id.to_owned(), SessionAction::StopAll);
    let draft = "half a sent\n\nthen the docs\n\nand the changelog".to_owned();
    let mut done = std::mem::take(&mut state.pending_actions);
    let wanted = [session("s-1"), session("s-2"), UiAction::Draft("s-1".to_owned(), draft)];
    assert!(state.should_quit && done.len() == wanted.len());
    done.retain(|action| !wanted.contains(action));
    assert_eq!(done, []);
    assert!(!format_exit_recap(&state).contains("background"));
}

#[test]
fn stop_and_quit_keeps_the_queue_when_an_old_message_is_recalled() {
    let mut state = working();
    if let Some(first) = state.session_mut("s-1") {
        first.input = "an old message".to_owned();
        first.history_idx = Some(0);
        first.history_draft = Some(("half a sent".to_owned(), Vec::new()));
    }
    state.run_command(CommandId::Quit);
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    state.keep_drafts();
    let draft = "half a sent\n\nthen the docs\n\nand the changelog".to_owned();
    assert!(
        state
            .pending_actions
            .contains(&UiAction::Draft("s-1".to_owned(), draft))
    );
}

#[test]
fn staying_changes_nothing() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    for key in [KeyEvent::from(KeyCode::Esc), ctrl_c] {
        let mut state = working();
        state.run_command(CommandId::Quit);
        handle_key(&mut state, KeyEvent::from(KeyCode::Char('x')));
        handle_paste(&mut state, "pasted");
        handle_key(&mut state, key);
        assert_eq!((state.screen, state.should_quit), (Screen::Session, false));
        assert!(state.pending_actions.is_empty() && state.view.input.is_empty());
    }
}

#[test]
fn the_first_choice_never_stops_work() {
    let mut state = working();
    state.run_command(CommandId::Quit);
    assert_eq!(state.leaving, Leaving::KeepRunning);
    // The server is gone while the question is open: what is picked is no longer on offer.
    state.background = false;
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.should_quit), (Screen::Session, false));
    state.run_command(CommandId::Quit);
    assert_eq!(state.leaving, Leaving::Stay);
}

#[test]
fn a_choice_can_be_clicked() {
    let mut state = working();
    state.look = Look::Term16;
    state.run_command(CommandId::Quit);
    let _ = frame::rows(&mut state, 120, 40);
    let hit = state.hits.iter().find(|hit| hit.target == "quit:1");
    let rect = hit.map(|hit| hit.rect).unwrap_or_default();
    assert!(!rect.is_empty());
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + 3,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    };
    handle_mouse(&mut state, click);
    assert!(state.should_quit && !state.pending_actions.is_empty());
}
