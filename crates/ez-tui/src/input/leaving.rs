//! `^c` and escape: closing, stopping and leaving.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::Setting;
use ez_protocol::MemberState;

use crate::commands::CommandId;
use crate::input::actions::open_setup_step;
use crate::input::connect::go_back_field;
use crate::input::prompt_screen;
use crate::store::{AppState, Leaving, Screen, SessionAction, UiAction};

/// Presses of `^c`, or of escape, that belong together.
const TWICE_MS: u64 = 2_000;

/// Keys of the question what to do with running sessions. It takes every key, so none reaches the prompt
/// behind it.
pub(super) fn handle_quit_key(state: &mut AppState, key: KeyEvent) {
    let (choices, picked) = (state.leaving_choices(), state.leaving_index());
    match key.code {
        KeyCode::Up => state.leaving = choices[picked.saturating_sub(1)],
        KeyCode::Down => state.leaving = choices[(picked + 1).min(choices.len() - 1)],
        KeyCode::Enter => state.leave(choices[picked]),
        KeyCode::Esc => state.leave(Leaving::Stay),
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => state.leave(Leaving::Stay),
        _ => {}
    }
}

/// `^c` clears what is written, then stops the turn, then quits when pressed again.
pub(super) fn handle_interrupt(state: &mut AppState) {
    state.key_awaited = false;
    if prompt_screen(state.screen) && !state.view.input.is_empty() {
        state.clear_input();
        return;
    }
    if state.view.is_busy() {
        state.tell(SessionAction::Cancel);
        state.toast = Some(("stopping turn".to_owned(), None, false));
        return;
    }
    let armed = state
        .quit_armed_ms
        .is_some_and(|at| state.tick_ms.saturating_sub(at) <= TWICE_MS);
    if armed {
        state.run_command(CommandId::Quit);
        return;
    }
    state.quit_armed_ms = Some(state.tick_ms);
    let working = state.sessions_open().filter(|open| open.is_busy()).count();
    let note = match working {
        0 => None,
        1 => Some("1 session is still working".to_owned()),
        many => Some(format!("{many} sessions are still working")),
    };
    state.toast = Some(("^c again to quit".to_owned(), note, false));
}

/// Escape closes what is open, stops the turn, and twice in a row opens rewind.
pub(super) fn handle_escape(state: &mut AppState) {
    if state.connect.is_some() {
        go_back_field(state);
    } else if state.screen == Screen::Session && state.view.member_state != MemberState::Idle {
        state.tell(SessionAction::Cancel);
        state.toast = Some(("stopping turn".to_owned(), None, false));
    } else if state.screen == Screen::Onboarding && state.tab > 0 {
        open_setup_step(state, state.tab - 1);
    } else if state.screen == Screen::Onboarding {
        leave_setup(state);
    } else if state.screen != Screen::Session && state.screen != Screen::Home {
        state.go_back();
        state.key_awaited = false;
    } else if state.screen == Screen::Session && state.view.input.is_empty() {
        let twice = state
            .escaped_ms
            .is_some_and(|at| state.tick_ms.saturating_sub(at) <= TWICE_MS);
        state.escaped_ms = (!twice).then_some(state.tick_ms);
        if twice {
            state.run_command(CommandId::Rewind);
        }
    }
}

/// Leaves setup at its first step: the first run goes on to the quick start, later runs go back.
fn leave_setup(state: &mut AppState) {
    let target = state.return_screen.take().unwrap_or(Screen::Session);
    state.key_awaited = false;
    state.query.clear();
    state.selected = 0;
    if target == Screen::QuickStart {
        if !state.onboarded {
            state.onboarded = true;
            state.push_action(UiAction::Save(vec![Setting::Onboarded(true)]));
        }
        state.open_screen(Screen::QuickStart);
        return;
    }
    state.open_screen(target);
}
