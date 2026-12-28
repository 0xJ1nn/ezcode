//! Full-screen terminal event loop driving ratatui and crossterm.

mod lean;
mod pace;
mod signals;
mod terminal;
mod wake;

use std::future::Future;
use std::io::{self, BufWriter, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crossterm::event::{EnableBracketedPaste, Event as TermEvent, KeyEventKind, MouseEventKind};
use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen, enable_raw_mode};
use crossterm::{execute, queue};
use ez_core::images::mention;
use ez_protocol::{UiAction, UiUpdate};
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::app::lean::Lean;
use crate::app::pace::Pace;
use crate::app::wake::{Wake, listen};
use crate::input::{handle_key, handle_mouse, osc52_sequence};
use crate::screens::recap::format_exit_recap;
use crate::screens::render;
use crate::store::{AppState, TranscriptItem, WindowUpdate};
pub use signals::TuiEnd;
use terminal::{MouseCapture, TerminalGuard};

/// Room for a whole frame, so the terminal gets it in one piece.
const FRAME_BYTES: usize = 256 * 1024;

type Term = Terminal<Lean<BufWriter<io::Stdout>>>;

/// Bidirectional channel bridge connecting `ez-tui` to the host session worker.
pub struct TuiBridge {
    /// Outbound user actions executed by the session runner.
    pub actions: mpsc::UnboundedSender<UiAction>,
    /// Inbound events, approvals, and state refreshes from the session runner.
    pub updates: mpsc::UnboundedReceiver<WindowUpdate>,
}

/// Runs the full-screen TUI connected to a live session worker via [`TuiBridge`].
pub fn run_tui_with_bridge(state: &mut AppState, bridge: TuiBridge) -> io::Result<TuiEnd> {
    run_tui_with_bridge_on_signal(state, bridge, signals::end_signals())
}

/// Runs the TUI until it quits or `signal` yields the number of a signal that ends it.
pub fn run_tui_with_bridge_on_signal<F>(state: &mut AppState, bridge: TuiBridge, signal: F) -> io::Result<TuiEnd>
where
    F: Future<Output = i32> + Send + 'static,
{
    enable_raw_mode()?;
    let guard = TerminalGuard;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableBracketedPaste)?;
    let mut mouse = MouseCapture::new();
    mouse.sync(state.mouse_enabled, &mut stdout)?;
    let backend = Lean::new(BufWriter::with_capacity(FRAME_BYTES, stdout));
    let mut terminal = Terminal::new(backend)?;
    let started = Instant::now();
    let result = event_loop(&mut terminal, state, bridge, started, signal, &mut mouse);
    drop(terminal);
    drop(guard);
    match result? {
        None => Ok(TuiEnd::Quit(format_exit_recap(state))),
        Some(number) => Ok(TuiEnd::Signal(number)),
    }
}

fn event_loop<F>(
    terminal: &mut Term,
    state: &mut AppState,
    bridge: TuiBridge,
    started: Instant,
    signal: F,
    mouse: &mut MouseCapture,
) -> io::Result<Option<i32>>
where
    F: Future<Output = i32> + Send + 'static,
{
    let wakes = listen(bridge.updates, signal)?;
    let mut shown = ShownToast::default();
    let mut pace = Pace::default();
    let mut held: Option<Wake> = None;
    state.glides.is_live = true;
    loop {
        state.tick_ms = started.elapsed().as_millis() as u64;
        state.now_unix = ez_core::clock::unix_secs();
        if let Some(number) = take_in(state, &wakes, &mut held, &mut pace, &bridge.actions)? {
            return Ok(Some(number));
        }
        state.keep_drafts();
        mouse.sync(state.mouse_enabled, terminal.backend_mut())?;
        flush_actions(state, &bridge.actions);
        if shown.expire(state) {
            pace.input();
        }
        // What is held back waits for a frame, so that one comes now.
        if held.is_some() || pace.wait_ms(state) == 0 {
            draw(terminal, state)?;
            pace.drawn(state);
        }
        if state.should_quit {
            return Ok(None);
        }
        if held.is_none() {
            let wait = pace.wait_ms(state).min(shown.left_ms(state));
            held = match wakes.recv_timeout(Duration::from_millis(wait)) {
                Ok(wake) => Some(wake),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            };
        }
    }
}

/// Draws a frame and hands it to the terminal whole, so it never shows half of one.
fn draw(terminal: &mut Term, state: &mut AppState) -> io::Result<()> {
    queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
    terminal.draw(|frame| {
        let area = frame.area();
        render(frame.buffer_mut(), area, state);
    })?;
    execute!(terminal.backend_mut(), EndSynchronizedUpdate)
}

/// Takes in everything that waits, up to the first thing that needs a fresh frame.
fn take_in(
    state: &mut AppState,
    wakes: &Receiver<Wake>,
    held: &mut Option<Wake>,
    pace: &mut Pace,
    actions: &mpsc::UnboundedSender<UiAction>,
) -> io::Result<Option<i32>> {
    while let Some(wake) = held.take().or_else(|| wakes.try_recv().ok()) {
        if pace.behind() && wake.needs_fresh_frame() {
            *held = Some(wake);
            return Ok(None);
        }
        match wake {
            Wake::Host(update) => {
                apply_update(state, *update);
                pace.news();
            }
            Wake::Term(event) => {
                if handle_terminal(state, event) {
                    pace.input();
                }
            }
            Wake::Lost(error) => {
                state.keep_drafts();
                flush_actions(state, actions);
                return Err(error);
            }
            Wake::Signal(number) => {
                state.keep_drafts();
                flush_actions(state, actions);
                return Ok(Some(number));
            }
        }
    }
    Ok(None)
}

/// Handles one terminal event and says whether it can have changed the screen.
fn handle_terminal(state: &mut AppState, event: TermEvent) -> bool {
    match event {
        TermEvent::Key(key) if key.kind == KeyEventKind::Release => return false,
        TermEvent::Key(key) => handle_key(state, key),
        TermEvent::Mouse(mouse) => match mouse.kind {
            MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_) => return false,
            _ => handle_mouse(state, mouse),
        },
        TermEvent::Paste(text) => crate::input::handle_paste(state, &text),
        TermEvent::Resize(_, _) => {}
        TermEvent::FocusGained | TermEvent::FocusLost => return false,
    }
    true
}

/// A toast is news, not a state: it goes away by itself. An error stays twice as long.
#[derive(Default)]
struct ShownToast {
    toast: Option<(String, Option<String>, bool)>,
    since_ms: u64,
}

impl ShownToast {
    /// Takes the toast away when its time is over, and says whether it did.
    fn expire(&mut self, state: &mut AppState) -> bool {
        if state.toast != self.toast {
            self.toast.clone_from(&state.toast);
            self.since_ms = state.tick_ms;
        }
        let over = self.toast.is_some() && self.left_ms(state) == 0;
        if over {
            state.toast = None;
            self.toast = None;
        }
        over
    }

    fn left_ms(&self, state: &AppState) -> u64 {
        let stays = match &self.toast {
            None => return u64::MAX,
            Some((_, _, true)) => 10_000,
            Some((_, _, false)) => 5_000,
        };
        (self.since_ms + stays).saturating_sub(state.tick_ms)
    }
}

fn apply_update(state: &mut AppState, update: WindowUpdate) {
    match update {
        WindowUpdate::Server(update) => apply_news(state, update),
        WindowUpdate::Background(on) => state.background = on,
        WindowUpdate::DoctorRows(rows) => state.checked(rows),
        WindowUpdate::KeyChecked(number, said) => state.key_checked(number, said),
        WindowUpdate::PastedImage(path) => state.insert_input(&format!("{} ", mention(&path))),
    }
}

fn apply_news(state: &mut AppState, update: UiUpdate) {
    match update {
        UiUpdate::Event(event) => state.apply_event(event),
        UiUpdate::Ask(id, ask) => {
            if let Some(view) = state.session_mut(&id) {
                view.pending_approval = Some(ask);
            }
        }
        UiUpdate::Answered(id) => {
            let now = state.tick_ms;
            if let Some(view) = state.session_mut(&id) {
                view.close_approval(now);
            }
        }
        UiUpdate::Queue(id, queue) => {
            if let Some(view) = state.session_mut(&id) {
                view.queued = queue;
            }
            if state.view.queued.is_empty() {
                state.queue_focus = None;
            }
        }
        UiUpdate::Mode(id, mode) => {
            if let Some(view) = state.session_mut(&id) {
                view.mode = mode;
            }
        }
        UiUpdate::Left(ids) => state.open_left(&ids),
        UiUpdate::Sessions(sessions) => {
            state.sessions = sessions;
            state.sessions_read = true;
        }
        UiUpdate::Changes(id, files) => {
            if let Some(view) = state.session_mut(&id) {
                view.changes.update(files);
            }
        }
        UiUpdate::ProjectFiles(id, files) => {
            if let Some(view) = state.session_mut(&id) {
                view.project_files = files;
            }
        }
        UiUpdate::GiveBack(id, text) => state.give_back(&id, text),
        UiUpdate::NoKey {
            session_id,
            provider,
            message,
        } => state.needs_key(session_id, &provider, message),
        UiUpdate::Forked(id) => state.open_session(&id),
        UiUpdate::Branch(id, branch) => {
            if let Some(view) = state.session_mut(&id) {
                view.branch = branch;
            }
        }
        UiUpdate::RewindPoints(id, points) => {
            if let Some(view) = state.session_mut(&id) {
                view.rewind_points = points;
            }
        }
        UiUpdate::Skills(None, skills) => state.skills = skills,
        UiUpdate::Skills(Some(id), skills) => {
            if let Some(view) = state.session_mut(&id) {
                view.skills = Some(skills);
            }
        }
        UiUpdate::Models(list) => state.take_models(list),
        UiUpdate::Replay {
            session_id,
            events,
            standing,
        } => state.replay(&session_id, events, standing),
        UiUpdate::Notice(id, text) => {
            if let Some(view) = state.session_mut(&id) {
                view.transcript.push(TranscriptItem::note(text));
            }
        }
        UiUpdate::CloseTab(id) => state.close_unopened(&id),
        UiUpdate::Toast { text, sub, error } => state.toast = Some((text, sub, error)),
    }
}

fn flush_actions(state: &mut AppState, tx: &mpsc::UnboundedSender<UiAction>) {
    for action in state.pending_actions.drain(..) {
        if let UiAction::Copy(text) = &action {
            // The terminal's own clipboard, which also reaches the user's machine over SSH.
            let _ = io::stdout().write_all(osc52_sequence(text).as_bytes());
            let _ = io::stdout().flush();
        }
        let _ = tx.send(action);
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use ez_protocol::ModelId;

    use super::*;
    use crate::preferences::PREFERENCES;
    use crate::store::Screen;

    #[test]
    fn mouse_capture_follows_the_preference() {
        let mut state = AppState::new(
            Screen::Settings,
            "/work",
            ModelId {
                provider: "fake".to_owned(),
                id: "scripted".to_owned(),
            },
        );
        state.mouse_enabled = false;
        let mouse = PREFERENCES
            .iter()
            .find(|pref| pref.name == "mouse")
            .map(|pref| pref.change);
        let Some(change) = mouse else {
            return;
        };
        let mut out = Vec::new();
        let mut capture = MouseCapture::new();
        assert!(capture.sync(state.mouse_enabled, &mut out).is_ok());
        assert!(out.is_empty(), "starting off sends nothing");

        change(&mut state);
        assert!(capture.sync(state.mouse_enabled, &mut out).is_ok());
        if cfg!(windows) {
            assert!(out.is_empty(), "Windows mouse capture uses the console API");
        } else {
            assert_eq!(String::from_utf8_lossy(&out).matches("\x1b[?1000h").count(), 1);
        }

        out.clear();
        assert!(capture.sync(state.mouse_enabled, &mut out).is_ok());
        assert!(out.is_empty(), "an unchanged preference sends nothing");

        change(&mut state);
        assert!(capture.sync(state.mouse_enabled, &mut out).is_ok());
        if cfg!(windows) {
            assert!(out.is_empty(), "Windows mouse capture uses the console API");
        } else {
            assert_eq!(String::from_utf8_lossy(&out).matches("\x1b[?1000l").count(), 1);
        }
    }

    #[test]
    fn a_signal_hands_over_an_unsent_draft() {
        let (actions, mut taken) = mpsc::unbounded_channel();
        let (tx, rx) = std::sync::mpsc::channel();
        let model = ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        };
        let mut state = AppState::new(Screen::Session, "/work", model);
        let id = state.view.id.clone();
        assert!(
            tx.send(Wake::Term(Event::Key(KeyEvent::new(
                KeyCode::Char('h'),
                KeyModifiers::NONE,
            ))))
            .is_ok()
        );
        assert!(tx.send(Wake::Signal(15)).is_ok());
        let mut held = None;
        let mut pace = Pace::default();
        let result = take_in(&mut state, &rx, &mut held, &mut pace, &actions);
        assert!(matches!(result, Ok(Some(15))), "{result:?}");
        let action = taken.try_recv();
        assert!(
            matches!(action, Ok(UiAction::Draft(ref got_id, ref text)) if *got_id == id && text == "h"),
            "{action:?}"
        );
    }
}
