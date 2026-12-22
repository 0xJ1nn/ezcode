//! The saved sessions Home and the sessions screen list.

use ez_core::SessionStore;
use ez_tui::store::SavedSession;

/// Saved sessions to list. One that nobody has written in yet is not worth going back to.
pub(crate) fn saved_sessions(store: &SessionStore) -> Vec<SavedSession> {
    store
        .list()
        .into_iter()
        .filter(|saved| saved.turns > 0)
        .map(|saved| SavedSession {
            id: saved.id,
            title: saved.title,
            folder: saved.cwd,
            model: saved.model,
            turns: saved.turns,
            active_at: saved.active_at,
        })
        .collect()
}
