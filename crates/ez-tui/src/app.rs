//! Full-screen terminal event loop driving ratatui and crossterm.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event as TermEvent,
};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::mpsc;

use crate::input::{handle_key, handle_mouse, osc52_sequence};
use crate::screens::render;
use crate::screens::setup_doctor::format_exit_recap;
use crate::store::{AppState, TranscriptItem, UiAction, UiUpdate};

/// Bidirectional channel bridge connecting `ez-tui` to the host session worker.
pub struct TuiBridge {
    /// Outbound user actions executed by the session runner.
    pub actions: mpsc::UnboundedSender<UiAction>,
    /// Inbound events, approvals, and state refreshes from the session runner.
    pub updates: mpsc::UnboundedReceiver<UiUpdate>,
}

/// Runs the full-screen TUI connected to a live session worker via [`TuiBridge`].
pub fn run_tui_with_bridge(state: &mut AppState, mut bridge: TuiBridge, enable_mouse: bool) -> io::Result<String> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableBracketedPaste)?;
    let mouse_on = enable_mouse && state.mouse_enabled;
    if mouse_on {
        execute!(stdout, EnableMouseCapture)?;
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let started = Instant::now();
    let result = event_loop(&mut terminal, state, &mut bridge, started);
    if mouse_on {
        let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
    }
    let _ = execute!(terminal.backend_mut(), DisableBracketedPaste);
    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();
    result?;
    Ok(format_exit_recap(state))
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut AppState,
    bridge: &mut TuiBridge,
    started: Instant,
) -> io::Result<()> {
    let tick_rate = Duration::from_millis(62);
    let mut shown = ShownToast::default();
    let mut redraw = Redraw::default();
    loop {
        state.tick_ms = started.elapsed().as_millis() as u64;
        state.now_unix = ez_core::clock::unix_secs();
        redraw.now |= drain_updates(state, &mut bridge.updates);
        flush_actions(state, &bridge.actions);
        shown.expire(state);
        if redraw.due(state) {
            terminal.draw(|frame| {
                let area = frame.area();
                render(frame.buffer_mut(), area, state);
            })?;
        }
        if state.should_quit {
            return Ok(());
        }
        if event::poll(tick_rate)? {
            redraw.now = true;
            match event::read()? {
                TermEvent::Key(key) => handle_key(state, key),
                TermEvent::Mouse(mouse) => handle_mouse(state, mouse),
                TermEvent::Paste(text) => crate::input::handle_paste(state, &text),
                TermEvent::Resize(_, _) | TermEvent::FocusGained | TermEvent::FocusLost => {}
            }
            flush_actions(state, &bridge.actions);
        }
    }
}

/// Decides when a frame is worth drawing: something happened, something moves, or the ages of
/// sessions are due to change. Waiting costs next to nothing that way.
struct Redraw {
    now: bool,
    last_ms: u64,
    moving: bool,
}

impl Default for Redraw {
    fn default() -> Self {
        Self {
            now: true,
            last_ms: 0,
            moving: true,
        }
    }
}

impl Redraw {
    fn due(&mut self, state: &AppState) -> bool {
        let moving = state.is_moving();
        // One more frame after the last move, so nothing is left half way.
        let due = self.now || moving || self.moving || state.tick_ms.saturating_sub(self.last_ms) >= 30_000;
        self.moving = moving;
        if due {
            self.now = false;
            self.last_ms = state.tick_ms;
        }
        due
    }
}

/// A toast is news, not a state: it goes away by itself. An error stays twice as long.
#[derive(Default)]
struct ShownToast {
    toast: Option<(String, Option<String>, bool)>,
    since_ms: u64,
}

impl ShownToast {
    fn expire(&mut self, state: &mut AppState) {
        if state.toast != self.toast {
            self.toast.clone_from(&state.toast);
            self.since_ms = state.tick_ms;
            return;
        }
        let failed = state.toast.as_ref().is_some_and(|(_, _, failed)| *failed);
        let stays = if failed { 10_000 } else { 5_000 };
        if state.tick_ms.saturating_sub(self.since_ms) >= stays {
            state.toast = None;
        }
    }
}

/// Takes in everything the host sent, and says whether there was anything.
fn drain_updates(state: &mut AppState, updates: &mut mpsc::UnboundedReceiver<UiUpdate>) -> bool {
    let mut any = false;
    while let Ok(update) = updates.try_recv() {
        any = true;
        match update {
            UiUpdate::Event(event) => state.apply_event(event),
            UiUpdate::Ask(id, ask) => {
                if let Some(view) = state.session_mut(&id) {
                    view.pending_approval = Some(ask);
                }
            }
            UiUpdate::DoctorRows(rows) => state.doctor_rows = rows,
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
            UiUpdate::Catalog(catalog) => {
                state.catalog = catalog;
                state.keep_own_model();
            }
            UiUpdate::Replay { session_id, events } => state.replay(&session_id, events),
            UiUpdate::Notice(id, text) => {
                if let Some(view) = state.session_mut(&id) {
                    view.transcript.push(TranscriptItem::note(text));
                }
            }
            UiUpdate::Toast { text, sub, error } => state.toast = Some((text, sub, error)),
        }
    }
    state.send_queued();
    any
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
