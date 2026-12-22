//! The saved sessions Home and the sessions screen list.

use ez_core::SessionStore;

/// Saved sessions to list. One that nobody has written in yet is not worth going back to.
pub(crate) fn saved_sessions(store: &SessionStore) -> Vec<(String, String, String, u64)> {
    store
        .list()
        .into_iter()
        .filter(|saved| saved.turns > 0)
        .map(|saved| (saved.id, saved.title, saved.model, saved.turns))
        .collect()
}
