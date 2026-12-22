//! Full-screen terminal event loop driving ratatui and crossterm.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event as TermEvent,
};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::mpsc;

use crate::input::{handle_key, handle_mouse};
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
    loop {
        state.tick_ms = started.elapsed().as_millis() as u64;
        state.now_unix = ez_core::clock::unix_secs();
        drain_updates(state, &mut bridge.updates);
        flush_actions(state, &bridge.actions);
        shown.expire(state);
        terminal.draw(|frame| {
            let area = frame.area();
            render(frame.buffer_mut(), area, state);
        })?;
        if state.should_quit {
            return Ok(());
        }
        if event::poll(tick_rate)? {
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

fn drain_updates(state: &mut AppState, updates: &mut mpsc::UnboundedReceiver<UiUpdate>) {
    while let Ok(update) = updates.try_recv() {
        match update {
            UiUpdate::Event(event) => state.apply_event(event),
            UiUpdate::Ask(id, ask) => {
                if let Some(view) = state.session_mut(&id) {
                    view.pending_approval = Some(ask);
                }
            }
            UiUpdate::DoctorRows(rows) => state.doctor_rows = rows,
            UiUpdate::Sessions(sessions) => state.sessions = sessions,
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
            UiUpdate::Catalog(catalog) => state.catalog = catalog,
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
}

fn flush_actions(state: &mut AppState, tx: &mpsc::UnboundedSender<UiAction>) {
    for action in state.pending_actions.drain(..) {
        let _ = tx.send(action);
    }
}
