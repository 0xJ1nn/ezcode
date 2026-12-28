//! What a language server prints beside its messages, kept to say why it ended.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;

/// How much of it is kept. Some servers log for as long as they run.
const MAX_KEPT_BYTES: usize = 4096;
/// How long the rest may take once a server has ended. A program it left behind can hold the pipe open.
const REST_WAIT: Duration = Duration::from_millis(500);

/// The end of what a server has printed.
#[derive(Debug, Clone)]
pub(crate) struct LastWords(watch::Receiver<Vec<u8>>);

impl LastWords {
    /// Reads until the server closes its side, so that it never waits for a full pipe.
    pub(crate) fn listen(mut printed: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let (keep, kept) = watch::channel(Vec::new());
        tokio::spawn(async move {
            let mut some = [0; 1024];
            while let Ok(read @ 1..) = printed.read(&mut some).await {
                keep.send_modify(|kept| {
                    kept.extend_from_slice(&some[..read]);
                    kept.drain(..kept.len().saturating_sub(MAX_KEPT_BYTES));
                });
            }
        });
        Self(kept)
    }

    /// The line that says most about the end: the last with an error, or else the last one.
    pub(crate) async fn of_the_end(&self) -> Option<String> {
        let mut kept = self.0.clone();
        // An error means that all of it has been read.
        let _ = tokio::time::timeout(REST_WAIT, async { while kept.changed().await.is_ok() {} }).await;
        let text = String::from_utf8_lossy(&kept.borrow()).into_owned();
        let lines = || text.lines().rev().map(str::trim).filter(|line| !line.is_empty());
        let line = lines()
            .find(|line| line.to_ascii_lowercase().contains("error"))
            .or_else(|| lines().next())?;
        Some(line.chars().filter(|sign| !ez_core::is_hidden(*sign)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{LastWords, MAX_KEPT_BYTES};

    #[tokio::test]
    async fn the_line_with_the_error_is_kept_and_a_long_log_is_not() {
        let log = "all is well\n".repeat(MAX_KEPT_BYTES);
        let printed = format!("{log}\u{1b}[31merror: no such thing\nsee the manual\n\n");
        let words = LastWords::listen(std::io::Cursor::new(printed.into_bytes()));
        assert_eq!(words.of_the_end().await.as_deref(), Some("[31merror: no such thing"));
        assert!(words.0.borrow().len() <= MAX_KEPT_BYTES);
        let words = LastWords::listen(std::io::Cursor::new(b"one\ntwo\n".to_vec()));
        assert_eq!(words.of_the_end().await.as_deref(), Some("two"));
        assert_eq!(LastWords::listen(tokio::io::empty()).of_the_end().await, None);
    }
}
