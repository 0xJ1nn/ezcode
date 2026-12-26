//! What a window does with sessions: start, open, close, leave, and change what they work with.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::clock::new_session_id;
use ez_core::config::Config;
use ez_core::{EventBus, LogError, Session, Setting};
use ez_protocol::Event;
use ez_tui::{SessionAction, UiAction, UiUpdate};
use tokio::sync::mpsc;

use crate::host::live::Live;
use crate::host::opening::load;
use crate::host::runner::Runner;
use crate::host::shelf::Kept;
use crate::host::{Host, SessionStatus, SharedConfigured, Told, Window, WindowId, config_for};
use crate::tui_session::session_setup;

/// One session that is held: its runner, and what its windows share.
pub(super) struct Slot {
    pub(super) live: Arc<Live>,
    /// The provider settings its turns connect with.
    pub(super) configured: SharedConfigured,
    runner: mpsc::UnboundedSender<Told>,
    cwd: PathBuf,
    /// Until the host has read that it rests. A turn that ends as its window closes was at work when
    /// the window closed, whichever thread is faster.
    pub(super) at_work: bool,
    /// Whether the last word was to stop everything. Such a session does not open by itself again.
    stopped: bool,
}

impl Slot {
    fn tell(&mut self, window: WindowId, action: SessionAction) {
        self.at_work = true;
        self.stopped = matches!(action, SessionAction::StopAll);
        self.live.tell(&self.runner, window, action);
    }
}

/// What a session begins with.
pub(super) struct Beginning<'a> {
    pub(super) id: &'a str,
    pub(super) folder: &'a Path,
    pub(super) events: Vec<Event>,
    pub(super) queue: Vec<String>,
    /// What was being written for it, when it is opened and not new.
    pub(super) draft: Option<String>,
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
            UiAction::Save(settings) => {
                let addresses: Vec<(String, String)> = settings.iter().filter_map(new_address).collect();
                self.save(window, settings);
                if !addresses.is_empty() {
                    self.share_addresses(&addresses);
                    self.refresh_catalog_for(window);
                }
            }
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
            UiAction::RerunDoctor => self.refresh_catalog_for(window),
            // Done in the window's own process, which has the terminal and the keychain at hand.
            UiAction::Copy(_)
            | UiAction::PasteImage
            | UiAction::SaveKey { .. }
            | UiAction::CheckKey { .. }
            | UiAction::OpenPage(_) => {}
        }
    }

    /// Tells every window and open session where providers are now, as each keeps its own settings.
    fn share_addresses(&self, addresses: &[(String, String)]) {
        let windows = self.windows.values().map(|window| &window.configured);
        for configured in windows.chain(self.sessions.values().map(|slot| &slot.configured)) {
            let mut configured = configured.lock().unwrap_or_else(PoisonError::into_inner);
            for (provider, address) in addresses {
                configured.set_address(provider, address);
            }
        }
    }

    /// Passes an action to its session, starting the session when this is the first one.
    fn tell(&mut self, window: WindowId, id: &str, action: SessionAction) {
        let Some(from) = self.windows.get(&window) else {
            return;
        };
        let updates = from.updates.clone();
        let current = from.start.cwd.clone();
        if !self.sessions.contains_key(id) {
            let (events, folder) = match load(self.store.as_ref(), id) {
                Ok(Some(events)) => {
                    let saved = events.iter().find_map(|event| match event {
                        Event::SessionStarted { cwd, .. } => Some(PathBuf::from(cwd)),
                        _ => None,
                    });
                    (events, saved.unwrap_or(current))
                }
                Ok(None) => (Vec::new(), current),
                Err(error) => return self.refuse(window, id, action, error.to_string()),
            };
            if !folder.is_dir() {
                return self.refuse(window, id, action, format!("{} is gone", folder.display()));
            }
            let beginning = Beginning {
                id,
                folder: &folder,
                events,
                queue: Vec::new(),
                draft: None,
            };
            self.begin(window, beginning);
        }
        if let Some(slot) = self.sessions.get_mut(id) {
            if !slot.live.is_shown_in(window) {
                slot.live.begin(window, updates);
            }
            slot.tell(window, action);
        }
    }

    /// Says in the session why nothing came of an action, and gives back what was written.
    fn refuse(&self, window: WindowId, id: &str, action: SessionAction, message: String) {
        let session_id = id.to_owned();
        let error = Event::SessionError {
            session_id,
            message,
            retryable: false,
        };
        self.send(window, UiUpdate::Event(error));
        let written = match action {
            SessionAction::Prompt(text) => text,
            SessionAction::Run(command) => format!("!{command}"),
            // The window still shows what it queued.
            _ => return,
        };
        self.send(window, UiUpdate::GiveBack(id.to_owned(), written));
    }

    /// Starts the runner of a session, with the settings and the environment of a window.
    pub(super) fn begin(&mut self, window: WindowId, beginning: Beginning<'_>) {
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
            Some(draft) => {
                let _ = live.join(window, updates.clone(), draft, || Ok(events));
            }
            None => live.begin(window, updates.clone()),
        }
        // A copy, since another window can bring this session other settings.
        let own = Arc::new(Mutex::new(
            configured.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        ));
        let runner = Runner::new(
            session,
            Arc::clone(&own),
            Arc::clone(&self.catalog),
            Arc::clone(&live),
            start.env.clone(),
        );
        let (sender, actions) = mpsc::unbounded_channel();
        self.tasks.spawn(runner.run(actions));
        let slot = Slot {
            live,
            configured: own,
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
        self.awaiting_first_window = false;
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
            let mut kept = self.shelf.take(&id).unwrap_or_else(|| Kept {
                cwd: left.start.cwd.clone(),
                opens: !saved,
                ..Kept::default()
            });
            kept.draft = draft;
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
                    slot.tell(window, action.clone());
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

    pub(super) fn toast(&self, window: WindowId, text: &str, sub: Option<String>, error: bool) {
        let text = text.to_owned();
        self.send(window, UiUpdate::Toast { text, sub, error });
    }

    pub(super) fn send(&self, window: WindowId, update: UiUpdate) {
        if let Some(window) = self.windows.get(&window) {
            let _ = window.updates.send(update);
        }
    }
}

/// The provider and the address a setting gives it.
fn new_address(setting: &Setting) -> Option<(String, String)> {
    let Setting::ProviderBaseUrl { provider, base_url } = setting else {
        return None;
    };
    Some((provider.clone(), base_url.clone()))
}
