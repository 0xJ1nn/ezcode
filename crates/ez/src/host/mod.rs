//! Runs the sessions behind the windows: one runner each, so they work side by side.
//!
//! A window sends [`UiAction`]s and draws [`UiUpdate`]s. Nothing here waits for a turn. Whether a window
//! is in this process or at the other end of a socket makes no difference here.

mod catalog;
mod live;
mod opening;
mod runner;
mod sessions;
mod shelf;
mod work;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use ez_core::SessionStore;
use ez_core::config::Config;
use ez_models::{CATALOG_CHECK, Catalog, default_catalog_cache_path};
use ez_protocol::{SessionAction, UiAction, UiUpdate};
use ez_tools::Environment;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior};

use crate::host::catalog::{SharedCatalog, lock};
pub(crate) use crate::host::live::Updates;
use crate::host::runner::skill_rows;
use crate::host::sessions::Slot;
use crate::host::shelf::Shelf;
use crate::providers::Configured;
use crate::tui_session::skills_for;

/// Tells the windows apart.
pub(crate) type WindowId = u64;

/// Something a window asked a session to do, and the window that asked when one did.
pub(super) struct Told {
    pub(super) window: Option<WindowId>,
    pub(super) action: SessionAction,
}

/// What a window starts from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Start {
    /// The config this run uses, flags included.
    pub(crate) cfg: Config,
    /// The config as the files have it.
    pub(crate) saved: Config,
    /// The folder new sessions work in.
    pub(crate) cwd: PathBuf,
    /// The variables its sessions' commands start with.
    pub(crate) env: Environment,
    /// Whether it opens what was left in its folder.
    pub(crate) opens_left: bool,
    /// Whether sessions started from this window skip `AGENTS.md` instructions.
    #[serde(default)]
    pub(crate) no_agents_md: bool,
}

impl Start {
    /// Takes in what an action changes for the sessions started after it.
    pub(crate) fn follow(&mut self, action: &UiAction) {
        // The next session starts with the model picked last, but always in the mode of the config:
        // working without questions is chosen for one session, not for all that follow.
        if let UiAction::Session(_, SessionAction::SwitchModel(model)) = action {
            if self.cfg.provider != model.provider {
                self.cfg.base_url = None;
                self.cfg.context_window = None;
            }
            self.cfg.provider = model.provider.clone();
            self.cfg.model = model.id.clone();
        } else if let UiAction::Save(settings) = action {
            for setting in settings {
                self.cfg.apply(setting.clone());
            }
        }
    }
}

/// Something for the host to do.
pub(crate) enum Msg {
    /// A window opened.
    Join(WindowId, Box<Start>, Updates),
    /// The user did something in a window.
    Act(WindowId, UiAction),
    /// A window closed.
    Leave(WindowId),
    /// A session has nothing left to do.
    Rested {
        /// The session's id.
        session: String,
        /// Whether it did any work since it last rested.
        worked: bool,
    },
    /// Somebody wants to know what the sessions do.
    #[cfg_attr(not(unix), allow(dead_code))]
    Status(oneshot::Sender<Vec<SessionStatus>>),
    /// A newer ez is there, at this path. It takes over once nothing is at work.
    #[cfg_attr(not(unix), allow(dead_code))]
    MakeWay {
        /// The program to go on with.
        program: PathBuf,
        /// Whether its windows can be served until then.
        understood: bool,
    },
    /// Nothing, except to see whether it is time to end.
    Look,
    /// End now.
    Stop,
}

/// What one session is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionStatus {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) cwd: PathBuf,
    /// Whether it waits for an answer.
    pub(crate) asks: bool,
    pub(crate) at_work: bool,
}

/// How a host ended.
#[derive(Debug, Clone, Default)]
pub(crate) struct End {
    /// The program that takes over, when a newer one is there.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) next: Option<PathBuf>,
    /// What came too late to be done.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) late: Vec<(WindowId, UiAction)>,
}

/// How long the host goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    /// While a window is open or a session is at work.
    Serving,
    /// Until nothing is at work; then this program takes over.
    MakingWay { program: PathBuf, understood: bool },
    /// No longer.
    Stopped,
}

/// The provider settings a window and its sessions work with.
type SharedConfigured = Arc<Mutex<Configured>>;

/// One open window.
struct Window {
    start: Start,
    /// What the config said about its model when the window opened. Its sessions share it.
    configured: SharedConfigured,
    updates: Updates,
    /// What is written in it and not sent, by session.
    drafts: HashMap<String, String>,
}

pub(crate) struct Host {
    phase: Phase,
    windows: HashMap<WindowId, Window>,
    sessions: HashMap<String, Slot>,
    shelf: Shelf,
    store: Option<SessionStore>,
    /// What is known about models, refreshed in the background.
    catalog: SharedCatalog,
    /// Whether no window has come yet and the first-call timer has not rung.
    awaiting_first_window: bool,
    own: mpsc::UnboundedSender<Msg>,
    tasks: JoinSet<()>,
}

impl Host {
    /// A host with nothing open. `shelf` is the file for what closed windows leave.
    pub(crate) fn new(own: mpsc::UnboundedSender<Msg>, shelf: Option<PathBuf>) -> Self {
        Self {
            phase: Phase::Serving,
            windows: HashMap::new(),
            sessions: HashMap::new(),
            shelf: Shelf::open(shelf),
            store: ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok()),
            catalog: Arc::new(RwLock::new(Catalog::load(
                default_catalog_cache_path().as_deref(),
                None,
            ))),
            awaiting_first_window: true,
            own,
            tasks: JoinSet::new(),
        }
    }

    /// Works until no window is open and no session is at work, or until it is told to end.
    pub(crate) async fn run(mut self, mut msgs: mpsc::UnboundedReceiver<Msg>) -> End {
        let mut checks = tokio::time::interval_at(Instant::now() + CATALOG_CHECK, CATALOG_CHECK);
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                msg = msgs.recv() => {
                    let Some(msg) = msg else { break };
                    self.take(msg);
                    if self.is_over() {
                        break;
                    }
                }
                _ = checks.tick() => self.check_list(),
            }
        }
        msgs.close();
        self.put_away();
        // Without their channels the runners stop; waiting lets them end the commands they started.
        while self.tasks.join_next().await.is_some() {}
        let mut late = Vec::new();
        while let Some(msg) = msgs.recv().await {
            if let Msg::Act(window, action) = msg {
                late.push((window, action));
            }
        }
        let next = match self.phase {
            Phase::MakingWay { program, .. } => Some(program),
            Phase::Serving | Phase::Stopped => None,
        };
        End { next, late }
    }

    fn take(&mut self, msg: Msg) {
        match msg {
            Msg::Join(id, start, updates) => self.join(id, *start, updates),
            Msg::Act(id, action) => self.act(id, action),
            Msg::Leave(id) => self.leave(id),
            Msg::Rested { session, worked } => self.rested(&session, worked),
            Msg::Status(reply) => {
                let _ = reply.send(self.status());
            }
            Msg::MakeWay { program, understood } => self.phase = Phase::MakingWay { program, understood },
            Msg::Look => self.awaiting_first_window = false,
            Msg::Stop => self.phase = Phase::Stopped,
        }
    }

    fn is_over(&self) -> bool {
        match self.phase {
            Phase::Serving => !self.awaiting_first_window && self.windows.is_empty() && !self.is_at_work(true),
            Phase::MakingWay { understood, .. } => !self.is_at_work(understood),
            Phase::Stopped => true,
        }
    }

    /// Whether a session has work left. One that waits for an answer nobody can give does not, when the
    /// windows to come would not understand this host.
    fn is_at_work(&self, understood: bool) -> bool {
        let at_work = |slot: &Slot| slot.at_work && (understood || !slot.live.waits_unseen());
        self.sessions.values().any(at_work)
    }

    fn join(&mut self, id: WindowId, start: Start, updates: Updates) {
        self.awaiting_first_window = false;
        let skills = skill_rows(&skills_for(&start.cwd));
        let _ = updates.send(UiUpdate::Skills(None, skills));
        // Before any session: what one cost is worked out as its events are read.
        let _ = updates.send(UiUpdate::Models(lock(&self.catalog).list.clone()));
        if start.opens_left {
            let left = self.shelf.left_in(&start.cwd);
            if !left.is_empty() {
                let _ = updates.send(UiUpdate::Left(left));
            }
        }
        let window = Window {
            configured: Arc::new(Mutex::new(Configured::new(&start.cfg))),
            start,
            updates,
            drafts: HashMap::new(),
        };
        let cfg = window.start.cfg.clone();
        let env = window.start.env.clone();
        self.windows.insert(id, window);
        self.list_sessions();
        self.refresh_catalog(cfg, env);
    }

    /// Sends the saved sessions to every window. Reading them all can take a moment.
    fn list_sessions(&self) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let windows = self.all_updates();
        tokio::task::spawn_blocking(move || {
            let sessions = crate::saved_sessions::saved_sessions(&store);
            for window in windows {
                let _ = window.send(UiUpdate::Sessions(sessions.clone()));
            }
        });
    }

    fn all_updates(&self) -> Vec<Updates> {
        self.windows.values().map(|window| window.updates.clone()).collect()
    }
}

/// Another project's own rules apply to a session that works there.
fn config_for(start: &Start, folder: &Path) -> Config {
    let mut cfg = start.cfg.clone();
    if folder != start.cwd
        && let Ok(theirs) = Config::load(Config::user_path().as_deref(), folder)
    {
        cfg.permissions = theirs.config.permissions;
    }
    cfg
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use ez_core::config::Config;
    use ez_protocol::{SessionAction, UiAction};
    use ez_tools::Environment;
    use tokio::sync::mpsc;

    use super::{Configured, Host, Msg, Start, Window};

    pub(super) fn window(cwd: &std::path::Path) -> Window {
        Window {
            start: Start {
                cfg: Config::default(),
                saved: Config::default(),
                cwd: cwd.to_owned(),
                env: Environment::current(),
                opens_left: true,
                no_agents_md: false,
            },
            configured: Arc::new(Mutex::new(Configured::new(&Config::default()))),
            updates: mpsc::unbounded_channel().0,
            drafts: HashMap::new(),
        }
    }

    #[tokio::test]
    async fn a_session_that_ends_as_its_window_closes_is_left_for_the_next_one() {
        let (own, mut inbox) = mpsc::unbounded_channel();
        let mut host = Host::new(own, None);
        host.store = None;
        let cwd = std::env::temp_dir();
        host.windows.insert(0, window(&cwd));
        let run = SessionAction::Run("true".to_owned());
        host.take(Msg::Act(0, UiAction::Session("s-1".to_owned(), run)));
        let mut rested = inbox.recv().await;
        while !matches!(rested, None | Some(Msg::Rested { worked: true, .. })) {
            rested = inbox.recv().await;
        }

        // The session rests, and the host reads that the window closed first.
        host.take(Msg::Leave(0));
        assert!(!host.is_over());
        rested.into_iter().for_each(|msg| host.take(msg));
        assert_eq!(host.shelf.left_in(&cwd), ["s-1"]);
        assert!(host.is_over());
    }
}
