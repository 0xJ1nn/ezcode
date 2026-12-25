//! Opens a session that was left, with what was still waiting in it.

use std::path::PathBuf;
use std::sync::PoisonError;

use ez_core::{LogError, SessionStore};
use ez_protocol::Event;
use ez_tui::UiUpdate;
use ez_tui::store::Standing;

use crate::host::sessions::Beginning;
use crate::host::{Host, WindowId};

/// The events of a session. One that nothing was sent in yet has no log.
pub(super) fn load(store: Option<&SessionStore>, id: &str) -> Result<Option<Vec<Event>>, LogError> {
    match store.map(|store| store.load(id)) {
        Some(Err(LogError::Missing(_))) | None => Ok(None),
        Some(loaded) => loaded.map(Some),
    }
}

impl Host {
    /// Tells the window its session could not be opened, and closes the tab it opened for it.
    pub(super) fn unopened(&self, window: WindowId, id: &str, error: &str) {
        self.toast(window, "cannot open session", Some(error.to_owned()), true);
        self.send(window, UiUpdate::CloseTab(id.to_owned()));
    }

    /// Opens a session in the folder it worked in, not in the window's.
    pub(super) fn open(&mut self, window: WindowId, id: &str) {
        let Some(from) = self.windows.get_mut(&window) else {
            return;
        };
        // It stays on the shelf until the session is open, so a log that cannot be read loses no message.
        let kept = self.shelf.get(id).cloned().unwrap_or_default();
        if !kept.draft.is_empty() {
            from.drafts.insert(id.to_owned(), kept.draft.clone());
        }
        if let Some(slot) = self.sessions.get(id) {
            let log = || load(self.store.as_ref(), id).map(Option::unwrap_or_default);
            match slot.live.join(window, from.updates.clone(), kept.draft, log) {
                Ok(_) => {
                    // It goes on with the address and key variable of the window that opened it last.
                    let given = from.configured.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    *slot.configured.lock().unwrap_or_else(PoisonError::into_inner) = given;
                    self.shelf.take(id);
                }
                Err(error) => self.unopened(window, id, &error.to_string()),
            }
            return;
        }
        let events = match load(self.store.as_ref(), id) {
            Ok(Some(events)) => events,
            // Its messages are still to be sent, so it begins now.
            Ok(None) if !kept.queue.is_empty() => Vec::new(),
            Ok(None) => return self.show_draft(window, id, kept.draft),
            Err(error) => return self.unopened(window, id, &error.to_string()),
        };
        let folder = events.iter().find_map(|event| {
            let Event::SessionStarted { cwd, .. } = event else {
                return None;
            };
            Some(PathBuf::from(cwd))
        });
        let left_in = Some(kept.cwd).filter(|cwd| events.is_empty() && !cwd.as_os_str().is_empty());
        let folder = folder.or(left_in).unwrap_or_else(|| from.start.cwd.clone());
        if !folder.is_dir() {
            let gone = format!("{} is gone", folder.display());
            return self.unopened(window, id, &gone);
        }
        let beginning = Beginning {
            id,
            folder: &folder,
            events,
            queue: kept.queue,
            draft: Some(kept.draft),
        };
        self.shelf.take(id);
        self.begin(window, beginning);
    }

    /// Shows a session that nothing was sent in yet. With no draft either, it is gone for good.
    fn show_draft(&mut self, window: WindowId, id: &str, draft: String) {
        self.shelf.take(id);
        let Some(from) = self.windows.get(&window).filter(|_| !draft.is_empty()) else {
            return;
        };
        let standing = Standing {
            mode: from.start.cfg.permissions.mode,
            draft,
            ..Standing::default()
        };
        let _ = from.updates.send(UiUpdate::Replay {
            session_id: id.to_owned(),
            events: Vec::new(),
            standing,
        });
    }
}

#[cfg(test)]
mod tests {
    use ez_core::SessionStore;
    use ez_tui::UiAction;
    use tokio::sync::mpsc;

    use crate::host::shelf::Kept;
    use crate::host::tests::window;
    use crate::host::{Host, Msg};

    #[test]
    fn a_session_that_cannot_be_opened_keeps_its_waiting_messages() {
        let cwd = std::env::temp_dir().join(format!("ez-unreadable-{}", std::process::id()));
        let mut host = Host::new(mpsc::unbounded_channel().0, None);
        host.store = SessionStore::open(&cwd).ok();
        let written = host
            .store
            .as_ref()
            .map(|store| std::fs::write(store.log_path("s-1"), "not json\n"));
        assert!(matches!(written, Some(Ok(()))));
        host.windows.insert(0, window(&cwd));
        let kept = Kept {
            cwd: cwd.clone(),
            draft: "half a sent".to_owned(),
            queue: vec!["next".to_owned()],
            opens: true,
        };
        host.shelf.put("s-1".to_owned(), kept.clone());

        host.take(Msg::Act(0, UiAction::Open("s-1".to_owned())));
        host.take(Msg::Leave(0));
        assert_eq!(host.shelf.get("s-1"), Some(&kept));

        host.windows.insert(0, window(&cwd));
        let empty = Kept {
            draft: String::new(),
            queue: Vec::new(),
            ..kept
        };
        host.shelf.put("s-2".to_owned(), empty);
        host.take(Msg::Act(0, UiAction::Open("s-2".to_owned())));
        assert_eq!(host.shelf.get("s-2"), None);
        assert!(host.sessions.is_empty(), "nothing was left in it");
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[tokio::test]
    async fn a_session_whose_first_message_was_never_sent_begins_with_it() {
        let cwd = std::env::temp_dir().join(format!("ez-unsent-{}", std::process::id()));
        let mut host = Host::new(mpsc::unbounded_channel().0, None);
        host.store = SessionStore::open(&cwd).ok();
        host.windows.insert(0, window(&cwd));
        let kept = Kept {
            cwd: cwd.clone(),
            draft: "half a sent".to_owned(),
            queue: vec!["next".to_owned()],
            opens: true,
        };
        host.shelf.put("s-1".to_owned(), kept);

        host.take(Msg::Act(0, UiAction::Open("s-1".to_owned())));
        assert_eq!(host.shelf.get("s-1"), None);
        let waiting = host.sessions.get("s-1").map(|slot| slot.live.queue());
        assert_eq!(waiting, Some(vec!["next".to_owned()]));
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn a_status_question_does_not_end_a_host_waiting_for_its_first_window() {
        let (own, _inbox) = mpsc::unbounded_channel();
        let mut host = Host::new(own, None);
        host.store = None;
        let (reply, _status) = tokio::sync::oneshot::channel();
        host.take(Msg::Status(reply));
        assert!(!host.is_over());
        host.take(Msg::Look);
        assert!(host.is_over());
    }
}
