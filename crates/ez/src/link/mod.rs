//! Connects the screen of this process to a host: the background server's, or one of its own when no
//! server can be reached.
//!
//! The screen never waits for any of it. What the user does before a host is there is kept and sent
//! once it is, and the same goes for the moment between a server that ends and the next one.

mod errands;
mod served;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use ez_core::secrets::{KeychainStore, SecretError, SecretStore};
use ez_core::session_log::default_sessions_dir;
use ez_protocol::{ModelId, PermissionMode, SessionAction, UiAction, UiUpdate};
use ez_tui::{TuiBridge, WindowUpdate};
use tokio::sync::mpsc;

use crate::clipboard::{copy, save_image};
use crate::commands::collect_doctor_rows;
use crate::host::{Host, Msg, Start};
use crate::link::errands::{ask_about, open_page};
use crate::providers::Configured;
use crate::saved_keys::remember_key;

/// Where the news for the screen goes.
type Screen = mpsc::UnboundedSender<WindowUpdate>;

/// How long a window that closes waits to hand over what it still has.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// The window of a host in the same process.
const ONLY: u64 = 0;

/// Opens a window on the sessions. The thread ends, with everything handed over, once the bridge is dropped.
pub(crate) fn open(start: Start) -> (TuiBridge, JoinHandle<()>) {
    let (actions, mut taken) = mpsc::unbounded_channel();
    let (updates, news) = mpsc::unbounded_channel();
    let link = Arc::new(Link::new(start));
    let thread = std::thread::spawn(move || {
        let (kept, screen) = (Arc::clone(&link), updates.clone());
        std::thread::spawn(move || kept.keep_connected(&screen));
        let mut errands = Vec::new();
        while let Some(action) = taken.blocking_recv() {
            let (cwd, updates) = (link.lock().start.cwd.clone(), updates.clone());
            errands.push(match action {
                UiAction::Copy(text) => std::thread::spawn(move || copy(&text)),
                UiAction::PasteImage => std::thread::spawn(move || paste_image(&updates)),
                UiAction::RerunDoctor => {
                    let link = Arc::clone(&link);
                    std::thread::spawn(move || check_up(&cwd, &updates));
                    link.pass(UiAction::RerunDoctor);
                    continue;
                }
                // Neither is waited for at the end: nobody is there to read the answer.
                UiAction::CheckKey {
                    number,
                    provider,
                    address,
                    key,
                } => {
                    let mut configured = Configured::new(&link.lock().start.cfg);
                    if let Some(address) = address {
                        configured.set_address(&provider, &address);
                    }
                    std::thread::spawn(move || {
                        let said = ask_about(&provider, &key, &configured);
                        let _ = updates.send(WindowUpdate::KeyChecked(number, said));
                    });
                    continue;
                }
                UiAction::OpenPage(page) => {
                    std::thread::spawn(move || open_page(&page, &updates));
                    continue;
                }
                UiAction::SaveKey { provider, key } => {
                    let link = Arc::clone(&link);
                    std::thread::spawn(move || {
                        if save_key(&provider, &key, &updates) {
                            check_up(&cwd, &updates);
                            link.pass(UiAction::RerunDoctor);
                        }
                    })
                }
                action => {
                    link.pass(action);
                    continue;
                }
            });
        }
        link.close();
        for errand in errands {
            let _ = errand.join();
        }
    });
    let bridge = TuiBridge { actions, updates: news };
    (bridge, thread)
}

fn paste_image(updates: &Screen) {
    let _ = updates.send(match save_image() {
        Some(path) => WindowUpdate::PastedImage(path.display().to_string()),
        None => WindowUpdate::Server(UiUpdate::Toast {
            text: "no image on the clipboard".to_owned(),
            sub: None,
            error: true,
        }),
    });
}

fn check_up(cwd: &Path, updates: &Screen) {
    let _ = updates.send(WindowUpdate::DoctorRows(collect_doctor_rows(cwd)));
}

/// Puts a key into the keychain, which asks the user in front of this window.
fn save_key(provider: &str, key: &str, updates: &Screen) -> bool {
    let (text, sub, error) = match KeychainStore.set(provider, key) {
        Ok(()) => {
            // Without the note the key still works. Only the list of providers may not show it.
            let _ = remember_key(provider);
            let sub = "stored in OS keychain".to_owned();
            (format!("saved {provider} key"), sub, false)
        }
        Err(SecretError::Backend { message, .. }) => (format!("{provider} key not saved"), message, true),
    };
    let sub = Some(sub);
    let _ = updates.send(UiUpdate::Toast { text, sub, error }.into());
    !error
}

/// The folder of the server, beside the sessions.
pub(crate) fn server_dir() -> Option<PathBuf> {
    Some(default_sessions_dir()?.parent()?.join("server"))
}

/// The file for what closed windows leave.
pub(crate) fn shelf_path() -> Option<PathBuf> {
    server_dir().map(|dir| dir.join("left.json"))
}

struct Link {
    state: Mutex<State>,
    /// Rings when there is something new to send, a host to send it to, or an end to it all.
    changed: Condvar,
}

struct State {
    start: Start,
    way: Way,
    /// What could not be sent yet, oldest first.
    waiting: Vec<UiAction>,
    tabs: BTreeMap<String, Tab>,
    closed: bool,
}

/// Where actions go.
enum Way {
    /// Nowhere at the moment.
    Down,
    Server(crate::server::Stream),
    Here(mpsc::UnboundedSender<Msg>, JoinHandle<()>),
}

/// What the next host has to be told about a session this window shows.
#[derive(Default)]
struct Tab {
    /// Whether it has a log to be opened from.
    begun: bool,
    draft: String,
    mode: Option<PermissionMode>,
    model: Option<ModelId>,
}

impl Link {
    fn new(start: Start) -> Self {
        let state = State {
            start,
            way: Way::Down,
            waiting: Vec::new(),
            tabs: BTreeMap::new(),
            closed: false,
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pass(&self, action: UiAction) {
        self.lock().pass(action);
        self.changed.notify_all();
    }

    /// Opens a way, and sends down it all that a new host has to know.
    fn connect(&self, way: Way) {
        let mut state = self.lock();
        state.way = way;
        // What it opens from now on is what this window had open.
        state.start.opens_left = false;
        let known: Vec<UiAction> = state.tabs.iter().flat_map(|(id, tab)| tab.known(id)).collect();
        let waiting = std::mem::take(&mut state.waiting);
        for action in known.into_iter().chain(waiting) {
            state.pass(action);
        }
        drop(state);
        self.changed.notify_all();
    }

    /// The screen is gone. Hands over what is left, and ends the host if it is in this process.
    fn close(&self) {
        let stuck = |state: &mut State| matches!(state.way, Way::Down) && !state.waiting.is_empty();
        let waited = self.changed.wait_timeout_while(self.lock(), LAST_WORDS, stuck);
        let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        state.closed = true;
        let way = std::mem::replace(&mut state.way, Way::Down);
        drop(state);
        self.changed.notify_all();
        if let Way::Here(host, thread) = way {
            let _ = host.send(Msg::Leave(ONLY));
            let _ = host.send(Msg::Stop);
            let _ = thread.join();
        }
    }

    /// Runs the host in this process.
    fn host_here(&self, updates: &Screen) {
        let (msgs, inbox) = mpsc::unbounded_channel();
        let start = Box::new(self.lock().start.clone());
        let (news, mut heard) = mpsc::unbounded_channel::<UiUpdate>();
        let _ = msgs.send(Msg::Join(ONLY, start, news));
        let screen = updates.clone();
        std::thread::spawn(move || {
            while let Some(update) = heard.blocking_recv() {
                if screen.send(update.into()).is_err() {
                    return;
                }
            }
        });
        let own = msgs.clone();
        let thread = std::thread::spawn(move || {
            if let Ok(runtime) = tokio::runtime::Runtime::new() {
                runtime.block_on(async { Host::new(own, shelf_path()).run(inbox).await });
            }
        });
        let _ = updates.send(WindowUpdate::Background(false));
        self.connect(Way::Here(msgs, thread));
    }
}

impl State {
    /// Sends an action, or keeps it until there is a way.
    fn pass(&mut self, action: UiAction) {
        let sent = match &mut self.way {
            Way::Down => false,
            Way::Server(stream) => {
                use std::io::Write;
                ez_protocol::line(&action)
                    .and_then(|line| stream.write_all(&line))
                    .is_ok()
            }
            Way::Here(host, _) => host.send(Msg::Act(ONLY, action.clone())).is_ok(),
        };
        if sent {
            self.note(&action);
        } else {
            self.way = Way::Down;
            self.waiting.push(action);
        }
    }

    /// Remembers what a host that comes after this one has to know.
    fn note(&mut self, action: &UiAction) {
        self.start.follow(action);
        if let UiAction::Open(id) = action {
            self.tab(id).begun = true;
        } else if let UiAction::Close(id) = action {
            self.tabs.remove(id);
        } else if let UiAction::Draft(id, text) = action {
            self.tab(id).draft.clone_from(text);
        } else if let UiAction::Session(id, action) = action {
            self.tab(id).note(action);
        }
    }

    fn tab(&mut self, id: &str) -> &mut Tab {
        self.tabs.entry(id.to_owned()).or_default()
    }
}

impl Tab {
    fn note(&mut self, action: &SessionAction) {
        if let SessionAction::SetMode(mode) = action {
            self.mode = Some(*mode);
        } else if let SessionAction::SwitchModel(model) = action {
            self.model = Some(model.clone());
        } else {
            self.begun |= matches!(
                action,
                SessionAction::Prompt(_) | SessionAction::Queue(_) | SessionAction::Run(_)
            );
        }
    }

    fn known(&self, id: &str) -> Vec<UiAction> {
        let tell = |action| UiAction::Session(id.to_owned(), action);
        // A session that has begun has its model in its log.
        let model = self.model.clone().filter(|_| !self.begun);
        let known = [
            self.begun.then(|| UiAction::Open(id.to_owned())),
            model.map(|model| tell(SessionAction::SwitchModel(model))),
            self.mode.map(|mode| tell(SessionAction::SetMode(mode))),
            (!self.draft.is_empty()).then(|| UiAction::Draft(id.to_owned(), self.draft.clone())),
        ];
        known.into_iter().flatten().collect()
    }
}
