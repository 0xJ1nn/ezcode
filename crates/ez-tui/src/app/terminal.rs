//! Restoring the terminal when the screen ends, even on a panic.

use std::io::{self, Write};

use crossterm::cursor::Show;
use crossterm::event::{DisableBracketedPaste, DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{LeaveAlternateScreen, disable_raw_mode};

/// Puts the terminal back the way it was when it is dropped.
pub(super) struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // The setting can have turned the mouse on since the start, and turning it off twice does no harm.
        let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
    }
}

/// Keeps terminal mouse reporting in step with the settings preference.
pub(super) struct MouseCapture {
    active: bool,
}

impl MouseCapture {
    /// Starts with the mouse not reported.
    pub(super) fn new() -> Self {
        Self { active: false }
    }

    /// Tells the terminal when the setting is no longer what it was told last.
    pub(super) fn sync(&mut self, enabled: bool, out: &mut impl Write) -> io::Result<()> {
        if enabled == self.active {
            return Ok(());
        }
        self.active = enabled;
        if enabled {
            execute!(out, EnableMouseCapture)
        } else {
            execute!(out, DisableMouseCapture)
        }
    }
}
