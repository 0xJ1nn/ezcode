//! The names of sessions. Whoever begins one names it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static OPENED: AtomicU64 = AtomicU64::new(0);

/// A session id no other session has: the second, the process and a count, since one process opens several.
pub fn new_session_id() -> String {
    let count = OPENED.fetch_add(1, Ordering::Relaxed);
    let second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    format!("s-{second}-{}-{count}", std::process::id())
}
