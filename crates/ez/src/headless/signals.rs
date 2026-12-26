//! The signals that stop a headless run, and the exit code each leaves.

use std::sync::{Arc, Mutex, PoisonError};

use tokio_util::sync::CancellationToken;

/// A signal that ended the run, with the exit code a shell expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interrupted {
    /// SIGINT or Ctrl-C.
    Interrupt,
    /// SIGTERM.
    #[cfg_attr(not(unix), allow(dead_code))]
    Terminate,
    /// The number of a signal that closed the screen.
    Screen(i32),
}

impl Interrupted {
    /// The conventional process exit code for this signal.
    pub(crate) fn exit_code(self) -> u8 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
            Self::Screen(number) => u8::try_from(128 + number).unwrap_or(1),
        }
    }
}

impl std::fmt::Display for Interrupted {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("stopped")
    }
}

impl std::error::Error for Interrupted {}

/// The exit code to use when a headless run was stopped by a signal.
pub(crate) fn interrupted_code(error: &anyhow::Error) -> Option<u8> {
    error.downcast_ref::<Interrupted>().map(|signal| signal.exit_code())
}

type SignalWatcher = (tokio::task::JoinHandle<()>, Arc<Mutex<Option<Interrupted>>>);

pub(super) fn start_watcher(cancel: &CancellationToken) -> SignalWatcher {
    let seen = Arc::new(Mutex::new(None));
    // Taken here and not in the task, so no ctrl+c comes before it.
    #[cfg(unix)]
    let task = {
        use tokio::signal::unix::{SignalKind, signal};
        let taken = (signal(SignalKind::interrupt()), signal(SignalKind::terminate()));
        tokio::spawn(watch_signals(taken, cancel.clone(), Arc::clone(&seen)))
    };
    #[cfg(not(unix))]
    let task = tokio::spawn(watch_signals(cancel.clone(), Arc::clone(&seen)));
    (task, seen)
}

#[cfg(unix)]
type Taken = std::io::Result<tokio::signal::unix::Signal>;

#[cfg(unix)]
async fn watch_signals(taken: (Taken, Taken), cancel: CancellationToken, seen: Arc<Mutex<Option<Interrupted>>>) {
    let (Ok(mut interrupt), Ok(mut terminate)) = taken else {
        return;
    };
    loop {
        let signal = tokio::select! {
            _ = interrupt.recv() => Interrupted::Interrupt,
            _ = terminate.recv() => Interrupted::Terminate,
        };
        record_signal(&seen, &cancel, signal);
    }
}

#[cfg(not(unix))]
async fn watch_signals(cancel: CancellationToken, seen: Arc<Mutex<Option<Interrupted>>>) {
    while tokio::signal::ctrl_c().await.is_ok() {
        record_signal(&seen, &cancel, Interrupted::Interrupt);
    }
}

fn record_signal(seen: &Mutex<Option<Interrupted>>, cancel: &CancellationToken, signal: Interrupted) {
    let mut held = seen.lock().unwrap_or_else(PoisonError::into_inner);
    if held.is_some() {
        // A second signal means the user does not want to wait for the turn to wind down.
        std::process::exit(i32::from(signal.exit_code()));
    }
    *held = Some(signal);
    drop(held);
    cancel.cancel();
}
