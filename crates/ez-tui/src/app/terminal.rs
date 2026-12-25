//! Restoring the terminal when the screen ends, even on a panic.

use std::io;

use crossterm::cursor::Show;
use crossterm::event::{DisableBracketedPaste, DisableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{LeaveAlternateScreen, disable_raw_mode};

/// Puts the terminal back the way it was when it is dropped.
pub(super) struct TerminalGuard {
    mouse_on: bool,
}

impl TerminalGuard {
    /// Guards a screen that has raw mode on.
    pub(super) fn new(mouse_on: bool) -> Self {
        Self { mouse_on }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.mouse_on {
            let _ = execute!(io::stdout(), DisableMouseCapture);
        }
        let _ = execute!(io::stdout(), DisableBracketedPaste);
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
    }
}
