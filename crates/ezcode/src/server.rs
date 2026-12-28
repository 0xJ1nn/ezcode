//! The way to the running sessions, from a window that has no engine of its own.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use ez_client::{Heard, HostHere, Link, Program, Tell};
use ez_protocol::{Config, Environment, SessionAction, Start, UiAction, UiUpdate};

use crate::live::Way;

const UNREACHABLE: &str = "The ezCODE server cannot be reached. Run ez in a terminal to see why.";

/// One window's connection. What the server says waits here until the window takes it.
pub struct Server {
    link: Arc<Link>,
    heard: Receiver<Heard>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

impl Server {
    /// Opens the connection on the side. `wake` is called each time there is something to take.
    pub fn open(
        ez: Option<PathBuf>,
        folder: PathBuf,
        env: Environment,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let start = Start {
            cfg: Config::default(),
            saved: Config::default(),
            cwd: folder,
            env,
            opens_left: false,
            no_agents_md: false,
            reads_files: true,
        };
        let (say, heard) = channel();
        let tell = move |news| {
            if say.send(news).is_ok() {
                wake();
            }
        };
        let ez = ez.and_then(|path| Program::at(path).ok());
        let link = Link::open_with(ez, start, tell, |_, tell| {
            tell(Heard::Update(Box::new(UiUpdate::Toast {
                text: UNREACHABLE.to_owned(),
                sub: None,
                error: true,
            })));
            Box::new(Nobody(tell))
        });
        Self { link, heard }
    }
}

impl Way for Server {
    fn act(&self, action: UiAction) {
        self.link.pass(action);
    }

    fn next(&self) -> Option<UiUpdate> {
        self.heard.try_iter().find_map(|heard| match heard {
            Heard::Update(update) => Some(*update),
            Heard::Background(_) => None,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.link.close();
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
