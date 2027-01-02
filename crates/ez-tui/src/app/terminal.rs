//! Restoring the terminal when the screen ends, even on a panic.

use std::io::{self, Write};

use crossterm::cursor::Show;
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableMouseCapture, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{LeaveAlternateScreen, disable_raw_mode};

/// Puts the terminal back the way it was when it is dropped.
pub(super) struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let _ = disable_keyboard_protocol(&mut out);
        // The setting can have turned the mouse on since the start, and turning it off twice does no harm.
        let _ = execute!(out, DisableMouseCapture, DisableBracketedPaste);
        let _ = disable_raw_mode();
        let _ = execute!(out, LeaveAlternateScreen, Show);
    }
}

/// Asks the terminal to send keys with their modifiers, so Shift+Enter is not a plain Enter.
///
/// Terminals that do not support the kitty keyboard protocol ignore the sequence. Windows reports
/// the Shift modifier through its console API, and crossterm's command has no Windows implementation.
pub(super) fn enable_keyboard_protocol(out: &mut impl Write) -> io::Result<()> {
    let _ = execute!(
        out,
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );
    Ok(())
}

/// Restores the keyboard flags the terminal had before this one was enabled.
pub(super) fn disable_keyboard_protocol(out: &mut impl Write) -> io::Result<()> {
    let _ = execute!(out, PopKeyboardEnhancementFlags);
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::{disable_keyboard_protocol, enable_keyboard_protocol};

    #[test]
    fn keyboard_protocol_is_requested_and_restored() {
        let mut out = Vec::new();
        assert!(enable_keyboard_protocol(&mut out).is_ok());
        assert!(disable_keyboard_protocol(&mut out).is_ok());
        #[cfg(not(windows))]
        assert_eq!(String::from_utf8_lossy(&out), "\x1b[>1u\x1b[<1u");
        #[cfg(windows)]
        assert!(out.is_empty());
    }
}
