//! One line for everything the screen waits for, so it sleeps until something happens.

use std::future::Future;
use std::io;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::store::WindowUpdate;

/// Something to take in.
pub(super) enum Wake {
    /// A key, a click, pasted text or a new size.
    Term(TermEvent),
    /// News from the session worker.
    Host(Box<WindowUpdate>),
    /// The terminal can no longer be read.
    Lost(io::Error),
    /// A signal that ends the screen, with its number.
    Signal(i32),
}

/// Starts listening to the terminal, the session worker and the ending signals.
pub(super) fn listen<F>(mut updates: UnboundedReceiver<WindowUpdate>, signal: F) -> io::Result<Receiver<Wake>>
where
    F: Future<Output = i32> + Send + 'static,
{
    let (tx, rx) = channel();
    let host = tx.clone();
    thread::Builder::new().name("ez-host".to_owned()).spawn(move || {
        while let Some(update) = updates.blocking_recv() {
            if host.send(Wake::Host(Box::new(update))).is_err() {
                return;
            }
        }
    })?;
    let keys = tx.clone();
    thread::Builder::new().name("ez-keys".to_owned()).spawn(move || {
        loop {
            let wake = event::read().map_or_else(Wake::Lost, Wake::Term);
            let lost = matches!(wake, Wake::Lost(_));
            if keys.send(wake).is_err() || lost {
                return;
            }
        }
    })?;
    super::signals::watch(signal, tx)?;
    Ok(rx)
}

impl Wake {
    /// Whether this has to meet the screen as the user saw it: a click lands on what was drawn, and most keys act
    /// on it. Text, the wheel and news from the worker do not, so many of them can share one frame.
    pub(super) fn needs_fresh_frame(&self) -> bool {
        match self {
            Self::Term(TermEvent::Key(key)) => {
                if key.kind == KeyEventKind::Release {
                    return false;
                }
                let typed = matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace);
                !typed || !(key.modifiers - KeyModifiers::SHIFT).is_empty()
            }
            Self::Term(TermEvent::Mouse(mouse)) => matches!(mouse.kind, MouseEventKind::Down(_)),
            Self::Term(_) | Self::Host(_) | Self::Lost(_) | Self::Signal(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    use super::Wake;

    #[test]
    fn a_click_and_a_command_key_wait_for_the_frame_before_them() {
        let key = |code, held| Wake::Term(Event::Key(KeyEvent::new(code, held))).needs_fresh_frame();
        assert!(!key(KeyCode::Char('a'), KeyModifiers::NONE));
        assert!(!key(KeyCode::Char('A'), KeyModifiers::SHIFT));
        assert!(key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert!(key(KeyCode::Enter, KeyModifiers::NONE));
        let mouse = |kind| {
            let (column, row, modifiers) = (1, 1, KeyModifiers::NONE);
            Wake::Term(Event::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers,
            }))
            .needs_fresh_frame()
        };
        assert!(!mouse(MouseEventKind::ScrollUp));
        assert!(mouse(MouseEventKind::Down(MouseButton::Left)));
    }

    #[test]
    fn a_key_release_never_needs_a_fresh_frame() {
        let mut key = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
        key.kind = crossterm::event::KeyEventKind::Release;
        assert!(!Wake::Term(Event::Key(key)).needs_fresh_frame());
    }
}
