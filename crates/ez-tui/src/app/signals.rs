//! Signals that end the screen and the thread that watches for them.

use std::future::Future;
use std::io;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use super::wake::Wake;

#[cfg(unix)]
const SIGHUP: i32 = 1;
#[cfg(unix)]
const SIGTERM: i32 = 15;

/// How the screen ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuiEnd {
    /// The user quit, and this text is printed after the screen closes.
    Quit(String),
    /// A signal with this number ended the screen.
    Signal(i32),
}

/// Polls `signal` once to register it, then sends the number it yields into `events`.
pub(super) fn watch<F>(signal: F, events: Sender<Wake>) -> io::Result<()>
where
    F: Future<Output = i32> + Send + 'static,
{
    let (ready, listening) = channel();
    thread::Builder::new().name("ez-signal".to_owned()).spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return;
        };
        let mut signal = Box::pin(signal);
        // Registering before the loop starts keeps an early signal from being missed.
        let first = runtime.block_on(std::future::poll_fn(|cx| {
            let poll = signal.as_mut().poll(cx);
            let _ = ready.send(());
            std::task::Poll::Ready(poll)
        }));
        let number = match first {
            std::task::Poll::Ready(number) => number,
            std::task::Poll::Pending => runtime.block_on(signal),
        };
        let _ = events.send(Wake::Signal(number));
    })?;
    let _ = listening.recv();
    Ok(())
}

/// Waits for SIGTERM or SIGHUP, or forever where there are no Unix signals.
pub(super) fn end_signals() -> impl Future<Output = i32> + Send + 'static {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        async {
            let (mut term, mut hup) = (signal(SignalKind::terminate()), signal(SignalKind::hangup()));
            match (term.as_mut(), hup.as_mut()) {
                (Ok(term), Ok(hup)) => tokio::select! {
                    _ = term.recv() => SIGTERM,
                    _ = hup.recv() => SIGHUP,
                },
                (Ok(term), Err(_)) => {
                    term.recv().await;
                    SIGTERM
                }
                (Err(_), Ok(hup)) => {
                    hup.recv().await;
                    SIGHUP
                }
                (Err(_), Err(_)) => std::future::pending().await,
            }
        }
    }
    #[cfg(not(unix))]
    std::future::pending()
}
