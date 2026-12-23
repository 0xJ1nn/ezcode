//! What a window does with sessions: start, open, close, leave, and change what they work with.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ez_core::clock::new_session_id;
use ez_core::config::Config;
use ez_core::{EventBus, LogError, Session, Setting};
use ez_protocol::Event;
use ez_tui::store::Standing;
use ez_tui::{SessionAction, UiAction, UiUpdate};
use tokio::sync::mpsc;

use crate::host::live::Live;
use crate::host::runner::Runner;
use crate::host::shelf::Kept;
use crate::host::{Host, SessionStatus, Window, WindowId, config_for};
use crate::tui_session::session_setup;

/// One session that is held: its runner, and what its windows share.
pub(super) struct Slot {
    pub(super) live: Arc<Live>,
    runner: mpsc::UnboundedSender<SessionAction>,
    cwd: PathBuf,
    /// Until the host has read that it rests. A turn that ends as its window closes was at work when
    /// the window closed, whichever thread is faster.
    pub(super) at_work: bool,
    /// Whether the last word was to stop everything. Such a session does not open by itself again.
    stopped: bool,
}

impl Slot {
    fn tell(&mut self, action: SessionAction) {
        self.at_work = true;
        self.stopped = matches!(action, SessionAction::StopAll);
        self.live.tell(&self.runner, action);
    }
}

/// What a session begins with.
struct Beginning<'a> {
    id: &'a str,
    folder: &'a Path,
    events: Vec<Event>,
    queue: Vec<String>,
    /// What was being written for it, when it is opened and not new.
    draft: Option<String>,
}

impl Host {
    pub(super) fn act(&mut self, window: WindowId, action: UiAction) {
        if let Some(window) = self.windows.get_mut(&window) {
            window.start.follow(&action);
        }
        match action {
            UiAction::Session(id, action) => self.tell(window, &id, action),
            UiAction::Open(id) => self.open(window, &id),
            UiAction::Close(id) => self.close(window, &id),
            UiAction::Draft(id, text) => {
                if let Some(window) = self.windows.get_mut(&window) {
                    window.drafts.insert(id, text);
                }
            }
            UiAction::Save(settings) => self.save(window, settings),
            UiAction::ForkSession(id) => {
                let fork = new_session_id();
                let result = self.store.as_ref().map(|store| store.fork(&id, &fork));
                if matches!(result, Some(Ok(_))) {
                    self.send(window, UiUpdate::Forked(fork));
                }
                self.report(window, result, "session forked", "cannot fork session");
            }
            UiAction::DeleteSession(id) => {
                if self.sessions.contains_key(&id) {
                    let why = Some("it is open or still working".to_owned());
                    return self.toast(window, "cannot delete session", why, true);
                }
                self.shelf.take(&id);
                let result = self.store.as_ref().map(|store| store.delete(&id));
                self.report(window, result, "session deleted", "cannot delete session");
            }
            // Done in the window's own process, which has the terminal and the keychain at hand.
            UiAction::Copy(_) | UiAction::PasteImage | UiAction::SaveKey { .. } | UiAction::RerunDoctor => {}
        }
    }

    /// Passes an action to its session, starting the session when this is the first one.
    fn tell(&mut self, window: WindowId, id: &str, action: SessionAction) {
        let Some(from) = self.windows.get(&window) else {
            return;
        };
        let updates = from.updates.clone();
        if !self.sessions.contains_key(id) {
            let folder = from.start.cwd.clone();
            let beginning = Beginning {
                id,
                folder: &folder,
                events: Vec::new(),
                queue: Vec::new(),
                draft: None,
            };
            self.begin(window, beginning);
        }
        if let Some(slot) = self.sessions.get_mut(id) {
            if !slot.live.is_shown_in(window) {
                slot.live.begin(window, updates);
            }
            slot.tell(action);
        }
    }

    /// Opens a session in the folder it worked in, not in the window's.
    fn open(&mut self, window: WindowId, id: &str) {
        let Some(from) = self.windows.get_mut(&window) else {
            return;
        };
        let updates = from.updates.clone();
        let kept = self.shelf.take(id).unwrap_or_default();
        if !kept.draft.is_empty() {
            from.drafts.insert(id.to_owned(), kept.draft.clone());
        }
        let load = || self.store.as_ref().map(|store| store.load(id));
        if let Some(slot) = self.sessions.get(id) {
            let log = || load().and_then(Result::ok).unwrap_or_default();
            return slot.live.join(window, updates, kept.draft, log);
        }
        let events = match load() {
            Some(Ok(events)) => events,
            // Something was written for it, and nothing was sent.
            _ if !kept.draft.is_empty() => {
                let standing = Standing {
                    mode: from.start.cfg.permissions.mode,
                    draft: kept.draft,
                    ..Standing::default()
                };
                let _ = updates.send(UiUpdate::Replay {
                    session_id: id.to_owned(),
                    events: Vec::new(),
                    standing,
                });
                return;
            }
            Some(Err(error)) => return self.toast(window, "cannot open session", Some(error.to_string()), true),
            None => return,
        };
        let folder = events.iter().find_map(|event| {
            let Event::SessionStarted { cwd, .. } = event else {
                return None;
            };
            Some(PathBuf::from(cwd))
        });
        let folder = folder.unwrap_or_else(|| from.start.cwd.clone());
        if !folder.is_dir() {
            let gone = Some(format!("{} is gone", folder.display()));
            return self.toast(window, "cannot open session", gone, true);
        }
        let beginning = Beginning {
            id,
            folder: &folder,
            events,
            queue: kept.queue,
            draft: Some(kept.draft),
        };
        self.begin(window, beginning);
    }

    /// Starts the runner of a session, with the settings and the environment of a window.
    fn begin(&mut self, window: WindowId, beginning: Beginning<'_>) {
        let Some(from) = self.windows.get(&window) else {
            return;
        };
        let Window {
            start,
            configured,
            updates,
            ..
        } = from;
        let Beginning {
            id,
            folder,
            events,
            queue,
            draft,
        } = beginning;
        let cfg = config_for(start, folder);
        let mode = cfg.permissions.mode;
        let live = Arc::new(Live::new(id.to_owned(), self.own.clone(), events.len(), mode, queue));
        let bus = EventBus::default();
        let windows = Arc::clone(&live);
        bus.read_with(move |event| {
            windows.event(event);
            true
        });
        let setup = session_setup(id.to_owned(), folder, &cfg, bus, self.store.clone());
        let session = if events.is_empty() {
            Session::start(setup)
        } else {
            Session::resume(setup, &events)
        };
        // Before the runner starts: it may have a queue to send, and the window must not miss any of it.
        match draft {
            Some(draft) => live.join(window, updates.clone(), draft, || events),
            None => live.begin(window, updates.clone()),
        }
        let runner = Runner::new(
            session,
            configured.clone(),
            Arc::clone(&self.catalog),
            Arc::clone(&live),
            start.env.clone(),
        );
        let (sender, actions) = mpsc::unbounded_channel();
        self.tasks.spawn(runner.run(actions));
        let slot = Slot {
            live,
            runner: sender,
            cwd: folder.to_path_buf(),
            at_work: true,
            stopped: false,
        };
        self.sessions.insert(id.to_owned(), slot);
    }

    /// Closes a tab. Without another window the session ends with it.
    fn close(&mut self, window: WindowId, id: &str) {
        if let Some(window) = self.windows.get_mut(&window) {
            window.drafts.remove(id);
        }
        if let Some(slot) = self.sessions.get(id) {
            slot.live.part(window);
            if !slot.live.is_shown() {
                self.sessions.remove(id);
            }
        }
    }

    /// A window closed. What is at work goes on; the rest is on disk.
    pub(super) fn leave(&mut self, window: WindowId) {
        let Some(mut left) = self.windows.remove(&window) else {
            return;
        };
        self.sessions.retain(|id, slot| {
            if !slot.live.part(window) || slot.live.is_shown() {
                return true;
            }
            let at_work = slot.at_work;
            let draft = left.drafts.remove(id).unwrap_or_default();
            // While it is at work the queue is its own.
            let queue = if at_work { Vec::new() } else { slot.live.queue() };
            if at_work || !draft.is_empty() || !queue.is_empty() {
                let kept = Kept {
                    cwd: slot.cwd.clone(),
                    draft,
                    queue,
                    opens: at_work && !slot.stopped,
                };
                self.shelf.put(id.clone(), kept);
            }
            at_work
        });
        for (id, draft) in left.drafts.into_iter().filter(|(_, draft)| !draft.is_empty()) {
            // Nothing was ever sent in it, so no list of sessions leads back to it.
            let saved = self.store.as_ref().is_some_and(|store| store.log_path(&id).exists());
            let kept = Kept {
                cwd: left.start.cwd.clone(),
                draft,
                queue: Vec::new(),
                opens: !saved,
            };
            self.shelf.put(id, kept);
        }
    }

    /// A session has nothing left to do. It is only held for the windows that show it.
    pub(super) fn rested(&mut self, id: &str, worked: bool) {
        if let Some(slot) = self.sessions.get_mut(id) {
            // It may have been told something since.
            slot.at_work = slot.live.is_at_work();
        }
        let over = |slot: &Slot| !slot.live.is_shown() && !slot.at_work;
        if self.sessions.get(id).is_some_and(over)
            && let Some(slot) = self.sessions.remove(id)
        {
            self.put_back(id, &slot, !slot.stopped);
        }
        if worked {
            self.list_sessions();
        }
    }

    /// Ends every session, and keeps what each still had to do.
    pub(super) fn put_away(&mut self) {
        for (id, slot) in std::mem::take(&mut self.sessions) {
            self.put_back(&id, &slot, slot.at_work && !slot.stopped);
        }
    }

    /// Keeps the messages a session still had to send, next to what its window left.
    fn put_back(&mut self, id: &str, slot: &Slot, opens: bool) {
        let queue = slot.live.queue();
        let mut kept = self.shelf.take(id).unwrap_or_default();
        if opens || !queue.is_empty() || !kept.draft.is_empty() {
            kept.cwd.clone_from(&slot.cwd);
            kept.opens |= opens;
            kept.queue = queue;
            self.shelf.put(id.to_owned(), kept);
        }
    }

    pub(super) fn status(&self) -> Vec<SessionStatus> {
        let saved = self.store.as_ref().map(|store| store.list()).unwrap_or_default();
        let titled = |id: &str| {
            saved
                .iter()
                .find(|saved| saved.id == id)
                .map(|saved| saved.title.clone())
        };
        let status = self.sessions.iter().map(|(id, slot)| SessionStatus {
            id: id.clone(),
            title: titled(id).unwrap_or_else(|| "new session".to_owned()),
            cwd: slot.cwd.clone(),
            asks: slot.live.has_question(),
            at_work: slot.at_work,
        });
        status.collect()
    }

    /// Writes settings, against what the files say and not against what a flag or a switch made
    /// of it for this run.
    fn save(&mut self, window: WindowId, settings: Vec<Setting>) {
        let Some(from) = self.windows.get_mut(&window) else {
            return;
        };
        let mut next = from.start.saved.clone();
        for setting in settings {
            // These are about how to work from now on, so the window's open sessions follow.
            let follow = if let Setting::Effort(effort) = &setting {
                Some(SessionAction::SetEffort(*effort))
            } else if let Setting::Sandbox(on) = &setting {
                Some(SessionAction::SetSandbox(*on))
            } else {
                None
            };
            if let Some(action) = follow {
                for slot in self.sessions.values_mut().filter(|slot| slot.live.is_shown_in(window)) {
                    slot.tell(action.clone());
                }
            }
            setting.apply(&mut next);
        }
        let Some(path) = Config::user_path() else {
            return;
        };
        match from.start.saved.save_changes(&next, &path) {
            Ok(()) => from.start.saved = next,
            Err(error) => self.toast(window, "cannot save config", Some(error.to_string()), true),
        }
    }

    fn report<T>(&self, window: WindowId, result: Option<Result<T, LogError>>, done: &str, failed: &str) {
        match result {
            Some(Ok(_)) => {
                self.toast(window, done, None, false);
                self.list_sessions();
            }
            Some(Err(error)) => self.toast(window, failed, Some(error.to_string()), true),
            None => {}
        }
    }

    fn toast(&self, window: WindowId, text: &str, sub: Option<String>, error: bool) {
        let text = text.to_owned();
        self.send(window, UiUpdate::Toast { text, sub, error });
    }

    fn send(&self, window: WindowId, update: UiUpdate) {
        if let Some(window) = self.windows.get(&window) {
            let _ = window.updates.send(update);
        }
    }
}
