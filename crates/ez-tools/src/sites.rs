//! Asks about the sites a fenced command wants to reach, and stops its clock while somebody thinks.

use ez_sandbox::AskSite;
use std::fmt;
#[cfg(unix)]
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
#[cfg(unix)]
use std::time::{Duration, Instant};

/// Who to ask about a site.
#[derive(Clone)]
pub struct Sites {
    #[cfg(unix)]
    ask: AskSite,
    #[cfg(unix)]
    waiting: std::sync::Arc<std::sync::Mutex<Waiting>>,
}

#[cfg(unix)]
#[derive(Default)]
struct Waiting {
    /// How many questions are open, and since when there is at least one.
    open: u32,
    since: Option<Instant>,
    /// How long there was one before that.
    before: Duration,
}

impl Sites {
    /// Asks `ask` about every site.
    pub fn new(ask: AskSite) -> Self {
        #[cfg(not(unix))]
        let _ = ask;
        Self {
            #[cfg(unix)]
            ask,
            #[cfg(unix)]
            waiting: std::sync::Arc::default(),
        }
    }

    /// The same question, with the time it takes counted.
    #[cfg(unix)]
    pub(crate) fn counted(&self) -> AskSite {
        let (ask, waiting) = (Arc::clone(&self.ask), Arc::clone(&self.waiting));
        Arc::new(move |site| {
            let (answer, waiting) = (ask(site), Arc::clone(&waiting));
            Box::pin(async move {
                {
                    let mut waiting = lock(&waiting);
                    waiting.open += 1;
                    waiting.since.get_or_insert_with(Instant::now);
                }
                let answer = answer.await;
                let mut waiting = lock(&waiting);
                waiting.open -= 1;
                if waiting.open == 0
                    && let Some(since) = waiting.since.take()
                {
                    waiting.before += since.elapsed();
                }
                answer
            })
        })
    }

    /// How long the command has waited for answers so far.
    #[cfg(unix)]
    pub(crate) fn waited(&self) -> Duration {
        let waiting = lock(&self.waiting);
        waiting.before + waiting.since.map_or(Duration::ZERO, |since| since.elapsed())
    }
}

impl fmt::Debug for Sites {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sites")
    }
}

#[cfg(unix)]
fn lock(waiting: &Mutex<Waiting>) -> MutexGuard<'_, Waiting> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}
