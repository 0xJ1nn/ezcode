//! The way to the running sessions, from a window that has no engine of its own.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use ez_client::{Heard, HostHere, Link, Program, Tell};
use ez_protocol::{Config, Environment, SessionAction, Start, UiAction, UiUpdate};

use crate::live::Way;
use crate::shell;

const UNREACHABLE: &str = "The ezCODE server cannot be reached. Run ez in a terminal to see why.";

/// One window's connection. It opens once your variables are known, and what you do before waits here.
pub struct Server {
    door: RefCell<Door>,
    folder: PathBuf,
    wake: Arc<dyn Fn() + Send + Sync>,
}

enum Door {
    /// Your shell is still saying its variables.
    Waits(Receiver<Environment>, Vec<UiAction>),
    /// What the server says stays in the second until the window takes it.
    Open(Arc<Link>, Receiver<Heard>),
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

impl Server {
    /// Opens the connection on the side. `wake` is called each time there is something to take.
    pub fn open(folder: PathBuf, env: Environment, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let (say, said) = channel();
        if let Some(shell) = shell::to_ask(&env).map(Path::to_path_buf) {
            let wake = Arc::clone(&wake);
            std::thread::spawn(move || {
                let asked = shell::variables(&shell).unwrap_or(env);
                // The window is closed when nobody listens.
                if say.send(asked).is_ok() {
                    wake();
                }
            });
        } else {
            // It has a place to go to, right here.
            let _ = say.send(env);
        }
        let server = Self {
            door: RefCell::new(Door::Waits(said, Vec::new())),
            folder,
            wake,
        };
        server.open_when_ready();
        server
    }

    fn open_when_ready(&self) {
        let mut door = self.door.borrow_mut();
        let Door::Waits(said, kept) = &mut *door else { return };
        let Ok(env) = said.try_recv() else { return };
        let (link, heard) = self.link(env);
        for action in kept.drain(..) {
            link.pass(action);
        }
        *door = Door::Open(link, heard);
    }

    fn link(&self, env: Environment) -> (Arc<Link>, Receiver<Heard>) {
        let ez = engine(&env).and_then(|path| Program::at(path).ok());
        let start = Start {
            cfg: Config::default(),
            saved: Config::default(),
            cwd: self.folder.clone(),
            env,
            opens_left: false,
            no_agents_md: false,
            reads_files: true,
        };
        let (say, heard) = channel();
        let wake = Arc::clone(&self.wake);
        let tell = move |news| {
            if say.send(news).is_ok() {
                wake();
            }
        };
        let link = Link::open_with(ez, start, tell, |_, tell| {
            tell(Heard::Update(Box::new(UiUpdate::Toast {
                text: UNREACHABLE.to_owned(),
                sub: None,
                error: true,
            })));
            Box::new(Nobody(tell))
        });
        (link, heard)
    }
}

/// The `ez` that runs the sessions: the one that came with this app, else the one on the path.
fn engine(env: &Environment) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ez.exe" } else { "ez" };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|own| Some(own.parent()?.join(name)));
    let paths = env.get("PATH").unwrap_or_default();
    let mut all = beside
        .into_iter()
        .chain(std::env::split_paths(paths).map(|folder| folder.join(name)));
    all.find(|file| file.is_file())
}

impl Way for Server {
    fn act(&self, action: UiAction) {
        self.open_when_ready();
        match &mut *self.door.borrow_mut() {
            Door::Waits(_, kept) => kept.push(action),
            Door::Open(link, _) => link.pass(action),
        }
    }

    fn next(&self) -> Option<UiUpdate> {
        self.open_when_ready();
        match &*self.door.borrow() {
            Door::Waits(..) => None,
            Door::Open(_, heard) => heard.try_iter().find_map(|heard| match heard {
                Heard::Update(update) => Some(*update),
                Heard::Background(_) => None,
            }),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Door::Open(link, _) = &*self.door.borrow() {
            link.close();
        }
    }
}

/// Stands in when no server can be started. It gives every message back and says why.
struct Nobody(Arc<Tell>);

impl HostHere for Nobody {
    fn act(&self, action: UiAction) -> bool {
        if let UiAction::Session(id, SessionAction::Prompt(words) | SessionAction::Run(words)) = action {
            let news = [
                UiUpdate::GiveBack(id.clone(), words),
                UiUpdate::Notice(id, UNREACHABLE.to_owned()),
            ];
            for news in news {
                (self.0)(Heard::Update(Box::new(news)));
            }
        }
        true
    }

    fn end(self: Box<Self>) {}
}
