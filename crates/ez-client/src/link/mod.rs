//! Connects a window to a host: the background server's, or one in its own process when no server can be reached.

mod served;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ez_protocol::{ModelId, PermissionMode, SessionAction, Start, UiAction, UiUpdate, line};

use crate::connect::Stream;
use crate::place::Program;

/// How long a window that closes waits to hand over what it still has.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// What a window hears.
#[derive(Debug, Clone)]
pub enum Heard {
    /// Said by whoever runs the sessions.
    Update(Box<UiUpdate>),
    /// Whether a background server runs them.
    Background(bool),
}

/// Where a window hears it.
pub type Tell = dyn Fn(Heard) + Send + Sync;

/// Runs the sessions in the window's own process.
pub trait HostHere: Send {
    /// Takes what the user did. False once it has ended.
    fn act(&self, action: UiAction) -> bool;
    /// Ends it and waits until it has.
    fn end(self: Box<Self>);
}

/// Opens a host in the window's own process.
type OpenHere = dyn Fn(Start, Arc<Tell>) -> Box<dyn HostHere> + Send + Sync;

/// One window's connection.
///
/// The window never waits for any of it. What the user does before a server is there is kept and sent once it
/// is, and the same goes for the moment between a server that ends and the next one.
pub struct Link {
    tell: Arc<Tell>,
    open_here: Box<OpenHere>,
    /// What it starts as the server. Without it there is none.
    program: Option<Program>,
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
    Server(Stream),
    Here(Box<dyn HostHere>),
}

/// What the next host has to be told about a session this window shows.
#[derive(Default)]
struct Tab {
    /// Whether it has a log to be opened from.
    begun: bool,
    /// Where it works, when that is not the folder of the window.
    folder: Option<PathBuf>,
    draft: String,
    mode: Option<PermissionMode>,
    model: Option<ModelId>,
}

impl Link {
    /// Opens a window of ez itself that starts from `start`, and connects it on the side.
    pub fn open(
        start: Start,
        tell: impl Fn(Heard) + Send + Sync + 'static,
        open_here: impl Fn(Start, Arc<Tell>) -> Box<dyn HostHere> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Self::open_with(Program::this().ok(), start, tell, open_here)
    }

    /// The same for a window of another program, which starts the ez in `program` as the server.
    pub fn open_with(
        program: Option<Program>,
        start: Start,
        tell: impl Fn(Heard) + Send + Sync + 'static,
        open_here: impl Fn(Start, Arc<Tell>) -> Box<dyn HostHere> + Send + Sync + 'static,
    ) -> Arc<Self> {
        let state = State {
            start,
            way: Way::Down,
            waiting: Vec::new(),
            tabs: BTreeMap::new(),
            closed: false,
        };
        let link = Arc::new(Self {
            tell: Arc::new(tell),
            open_here: Box::new(open_here),
            program,
            state: Mutex::new(state),
            changed: Condvar::new(),
        });
        let kept = Arc::clone(&link);
        std::thread::spawn(move || kept.keep_connected());
        link
    }

    /// What the next session starts from.
    pub fn start(&self) -> Start {
        self.lock().start.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends what the user did, or keeps it until there is a way.
    pub fn pass(&self, action: UiAction) {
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

    /// The window is gone. Hands over what is left, and ends the host if it is in this process.
    pub fn close(&self) {
        let stuck = |state: &mut State| matches!(state.way, Way::Down) && !state.waiting.is_empty();
        let waited = self.changed.wait_timeout_while(self.lock(), LAST_WORDS, stuck);
        let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        state.closed = true;
        let way = std::mem::replace(&mut state.way, Way::Down);
        drop(state);
        self.changed.notify_all();
        if let Way::Here(host) = way {
            host.end();
        }
    }

    /// Goes on without a server.
    fn host_here(&self) {
        let host = (self.open_here)(self.lock().start.clone(), Arc::clone(&self.tell));
        (self.tell)(Heard::Background(false));
        self.connect(Way::Here(host));
    }
}

impl State {
    /// Sends an action, or keeps it until there is a way.
    fn pass(&mut self, action: UiAction) {
        let sent = match &mut self.way {
            Way::Down => false,
            Way::Server(stream) => {
                use std::io::Write;
                line(&action).and_then(|line| stream.write_all(&line)).is_ok()
            }
            Way::Here(host) => host.act(action.clone()),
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
        if let UiAction::Begin(id, folder) = action {
            self.tab(id).folder = Some(folder.clone());
        } else if let UiAction::Open(id) = action {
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
        let folder = self.folder.clone().filter(|_| !self.begun);
        let known = [
            folder.map(|folder| UiAction::Begin(id.to_owned(), folder)),
            self.begun.then(|| UiAction::Open(id.to_owned())),
            model.map(|model| tell(SessionAction::SwitchModel(model))),
            self.mode.map(|mode| tell(SessionAction::SetMode(mode))),
            (!self.draft.is_empty()).then(|| UiAction::Draft(id.to_owned(), self.draft.clone())),
        ];
        known.into_iter().flatten().collect()
    }
}
