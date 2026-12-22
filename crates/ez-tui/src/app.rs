//! Full-screen terminal event loop driving ratatui and crossterm.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event as TermEvent,
};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ez_protocol::{Event as CoreEvent, MemberState};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::{broadcast, mpsc};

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

/// Runs the full-screen TUI until the user exits, returning the plain-text exit recap.
pub fn run_tui(
    state: &mut AppState,
    mut bus: Option<broadcast::Receiver<CoreEvent>>,
    enable_mouse: bool,
) -> io::Result<String> {
    let (_tx, rx) = mpsc::unbounded_channel();
    let (atx, _arx) = mpsc::unbounded_channel();
    let mut bridge = TuiBridge {
        actions: atx,
        updates: rx,
    };
    run_tui_inner(state, bus.as_mut(), Some(&mut bridge), enable_mouse)
}

/// Runs the full-screen TUI connected to a live session worker via [`TuiBridge`].
pub fn run_tui_with_bridge(state: &mut AppState, mut bridge: TuiBridge, enable_mouse: bool) -> io::Result<String> {
    run_tui_inner(state, None, Some(&mut bridge), enable_mouse)
}

fn run_tui_inner(
    state: &mut AppState,
    mut bus: Option<&mut broadcast::Receiver<CoreEvent>>,
    mut bridge: Option<&mut TuiBridge>,
    enable_mouse: bool,
) -> io::Result<String> {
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
    let result = event_loop(&mut terminal, state, &mut bus, &mut bridge, started);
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
    bus: &mut Option<&mut broadcast::Receiver<CoreEvent>>,
    bridge: &mut Option<&mut TuiBridge>,
    started: Instant,
) -> io::Result<()> {
    let tick_rate = Duration::from_millis(62);
    loop {
        state.tick_ms = started.elapsed().as_millis() as u64;
        if let Some(rx) = bus.as_mut() {
            while let Ok(core_event) = rx.try_recv() {
                state.apply_event(core_event);
            }
        }
        if let Some(conn) = bridge.as_mut() {
            drain_updates(state, &mut conn.updates);
            flush_actions(state, &conn.actions);
        }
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
            if let Some(conn) = bridge.as_mut() {
                flush_actions(state, &conn.actions);
            }
        }
    }
}

fn drain_updates(state: &mut AppState, updates: &mut mpsc::UnboundedReceiver<UiUpdate>) {
    while let Ok(update) = updates.try_recv() {
        match update {
            UiUpdate::Event(event) => state.apply_event(event),
            UiUpdate::ApprovalRequest(ask) => state.pending_approval = Some(ask),
            UiUpdate::DoctorRows(rows) => state.doctor_rows = rows,
            UiUpdate::Sessions(sessions) => state.sessions = sessions,
            UiUpdate::Catalog(catalog) => state.catalog = catalog,
            UiUpdate::ReplaceTranscript { session_id, events } => state.replace_transcript(session_id, events),
            UiUpdate::Notice(text) => state.transcript.push(TranscriptItem::Notice { text }),
            UiUpdate::Toast { text, sub, error } => state.toast = Some((text, sub, error)),
        }
    }
    if state.member_state == MemberState::Idle
        && !state.queued.is_empty()
        && state.pending_actions.is_empty()
        && state.pending_approval.is_none()
    {
        let next = state.queued.remove(0);
        state.push_action(UiAction::SubmitPrompt(next));
    }
}

fn flush_actions(state: &mut AppState, tx: &mpsc::UnboundedSender<UiAction>) {
    for action in state.pending_actions.drain(..) {
        let _ = tx.send(action);
    }
}
