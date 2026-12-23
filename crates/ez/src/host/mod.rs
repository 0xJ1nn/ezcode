//! Runs the sessions behind the screen: one runner each, so they work side by side.
//!
//! The screen sends [`UiAction`]s and draws [`UiUpdate`]s. Nothing here waits for a turn.

mod answers;
mod runner;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use std::thread::JoinHandle;

use ez_core::clock::new_session_id;
use ez_core::config::Config;
use ez_core::secrets::{KeychainStore, SecretError, SecretStore};
use ez_core::{EventBus, Session, SessionStore, Setting};
use ez_models::{Catalog, default_catalog_cache_path};
use ez_protocol::Event;
use ez_tui::{SessionAction, TuiBridge, UiAction, UiUpdate};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::clipboard::copy;
use crate::commands::collect_doctor_rows;
use crate::host::runner::{Address, Runner, skill_rows};
use crate::tui_session::{session_setup, skills_for};

/// What the host starts from.
pub(crate) struct Start {
    /// The config this run uses, flags included.
    pub cfg: Config,
    /// The config as the files have it.
    pub saved: Config,
    /// The folder new sessions work in.
    pub cwd: PathBuf,
}

struct Host {
    cfg: Config,
    saved: Config,
    cwd: PathBuf,
    /// Where the configured provider answers. It never applies to another provider.
    address: Address,
    store: Option<SessionStore>,
    bus: EventBus,
    updates: mpsc::UnboundedSender<UiUpdate>,
    /// What is known about models, refreshed in the background.
    catalog: SharedCatalog,
    running: HashMap<String, mpsc::UnboundedSender<SessionAction>>,
    tasks: JoinSet<()>,
}

/// Starts the host on its own thread. It ends, with every command it runs, once the bridge is dropped.
pub(crate) fn start(start: Start) -> (TuiBridge, JoinHandle<()>) {
    let (action_tx, action_rx) = mpsc::unbounded_channel();
    let (update_tx, update_rx) = mpsc::unbounded_channel();
    let thread = std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Runtime::new() {
            runtime.block_on(run(start, action_rx, update_tx));
        }
    });
    let bridge = TuiBridge {
        actions: action_tx,
        updates: update_rx,
    };
    (bridge, thread)
}

async fn run(start: Start, mut actions: mpsc::UnboundedReceiver<UiAction>, updates: mpsc::UnboundedSender<UiUpdate>) {
    let bus = EventBus::default();
    let screen = updates.clone();
    bus.read_with(move |event| screen.send(UiUpdate::Event(event.clone())).is_ok());
    let mut host = Host {
        address: Address {
            provider: start.cfg.provider.clone(),
            base_url: start.cfg.base_url.clone(),
        },
        cfg: start.cfg,
        saved: start.saved,
        cwd: start.cwd,
        store: ez_core::session_log::default_sessions_dir().and_then(|dir| SessionStore::open(dir).ok()),
        bus,
        catalog: Arc::new(RwLock::new(Catalog::load(
            default_catalog_cache_path().as_deref(),
            None,
        ))),
        updates,
        running: HashMap::new(),
        tasks: JoinSet::new(),
    };
    let skills = skill_rows(&skills_for(&host.cwd));
    let _ = host.updates.send(UiUpdate::Skills(None, skills));
    host.list_sessions();
    let _ = host.updates.send(UiUpdate::Catalog(lock(&host.catalog).clone()));
    refresh_catalog(Arc::clone(&host.catalog), host.updates.clone());
    while let Some(action) = actions.recv().await {
        host.handle(action);
    }
    // Closing their channels stops the runners; waiting lets them end the commands they started.
    host.running.clear();
    while host.tasks.join_next().await.is_some() {}
}

/// The catalog every session reads its model's limits from.
pub(super) type SharedCatalog = Arc<RwLock<Catalog>>;

/// Reads the catalog, also after a panic elsewhere: it is only ever replaced whole.
pub(super) fn lock(catalog: &SharedCatalog) -> RwLockReadGuard<'_, Catalog> {
    catalog.read().unwrap_or_else(PoisonError::into_inner)
}

fn refresh_catalog(shared: SharedCatalog, updates: mpsc::UnboundedSender<UiUpdate>) {
    tokio::spawn(async move {
        let mut catalog = lock(&shared).clone();
        if matches!(catalog.refresh(default_catalog_cache_path().as_deref()).await, Ok(true)) {
            *shared.write().unwrap_or_else(PoisonError::into_inner) = catalog.clone();
            let _ = updates.send(UiUpdate::Catalog(catalog));
        }
    });
}

/// Reads the saved sessions and sends them to the screen. Reading them all can take a moment.
fn list_sessions(store: SessionStore, updates: mpsc::UnboundedSender<UiUpdate>) {
    tokio::task::spawn_blocking(move || {
        let _ = updates.send(UiUpdate::Sessions(crate::saved_sessions::saved_sessions(&store)));
    });
}

impl Host {
    fn handle(&mut self, action: UiAction) {
        match action {
            UiAction::Session(id, action) => self.tell(id, action),
            UiAction::Open(id) => self.open(&id),
            UiAction::Close(id) => {
                self.running.remove(&id);
            }
            UiAction::Save(settings) => self.save(settings),
            UiAction::SaveKey { provider, key } => self.save_key(&provider, &key),
            UiAction::ForkSession(id) => {
                let fork = new_session_id();
                let result = self.store.as_ref().map(|store| store.fork(&id, &fork));
                if matches!(result, Some(Ok(_))) {
                    let _ = self.updates.send(UiUpdate::Forked(fork));
                }
                self.report(result, "session forked", "cannot fork session");
            }
            UiAction::DeleteSession(id) => {
                let result = self.store.as_ref().map(|store| store.delete(&id));
                self.report(result, "session deleted", "cannot delete session");
            }
            UiAction::Copy(text) => {
                tokio::task::spawn_blocking(move || copy(&text));
            }
            UiAction::RerunDoctor => {
                self.check_up();
            }
        }
    }

    /// Looks the setup over. It runs a dozen programs, so nothing waits for it.
    fn check_up(&self) {
        let (cwd, updates) = (self.cwd.clone(), self.updates.clone());
        tokio::task::spawn_blocking(move || {
            let _ = updates.send(UiUpdate::DoctorRows(collect_doctor_rows(&cwd)));
        });
    }

    /// Passes an action to its session, starting the session when this is the first one.
    fn tell(&mut self, id: String, action: SessionAction) {
        // The next session starts with the model picked last, but always in the mode of the config:
        // working without questions is chosen for one session, not for all that follow.
        if let SessionAction::SwitchModel(model) = &action {
            self.cfg.provider = model.provider.clone();
            self.cfg.model = model.id.clone();
        }
        if let Some(runner) = self.running.get(&id) {
            let _ = runner.send(action);
            return;
        }
        let setup = session_setup(id, &self.cwd, &self.cfg, self.bus.clone(), self.store.clone());
        let runner = self.run(Session::start(setup));
        let _ = runner.send(action);
    }

    /// Opens a saved session in the folder it worked in, not in this one.
    fn open(&mut self, id: &str) {
        if self.running.contains_key(id) {
            return;
        }
        let events = match self.store.as_ref().map(|store| store.load(id)) {
            Some(Ok(events)) => events,
            Some(Err(error)) => return self.toast("cannot open session", Some(error.to_string()), true),
            None => return,
        };
        let folder = events.iter().find_map(|event| match event {
            Event::SessionStarted { cwd, .. } => Some(PathBuf::from(cwd)),
            _ => None,
        });
        let folder = folder.unwrap_or_else(|| self.cwd.clone());
        if !folder.is_dir() {
            return self.toast(
                "cannot open session",
                Some(format!("{} is gone", folder.display())),
                true,
            );
        }
        let cfg = self.config_for(&folder);
        let setup = session_setup(id.to_owned(), &folder, &cfg, self.bus.clone(), self.store.clone());
        self.run(Session::resume(setup, &events));
        let _ = self.updates.send(UiUpdate::Replay {
            session_id: id.to_owned(),
            events,
        });
    }

    /// Another project's own rules apply to a session that works there.
    fn config_for(&self, folder: &Path) -> Config {
        if folder == self.cwd {
            return self.cfg.clone();
        }
        let theirs = Config::load(Config::user_path().as_deref(), folder).map(|loaded| loaded.config);
        let mut cfg = self.cfg.clone();
        if let Ok(theirs) = theirs {
            cfg.permissions = theirs.permissions;
        }
        cfg
    }

    fn run(&mut self, session: Session) -> mpsc::UnboundedSender<SessionAction> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.running.insert(session.id.clone(), sender.clone());
        let runner = Runner::new(
            session,
            self.address.clone(),
            Arc::clone(&self.catalog),
            self.updates.clone(),
            self.store.clone(),
        );
        self.tasks.spawn(runner.run(receiver));
        sender
    }

    /// Applies settings now, and writes them against what the files say, not against what a flag or a
    /// switch made of it for this run.
    fn save(&mut self, settings: Vec<Setting>) {
        let mut next = self.saved.clone();
        for setting in settings {
            // These are about how to work from now on, so the open sessions follow.
            let follow = match &setting {
                Setting::Effort(effort) => Some(SessionAction::SetEffort(*effort)),
                Setting::Sandbox(on) => Some(SessionAction::SetSandbox(*on)),
                _ => None,
            };
            if let Some(action) = follow {
                for runner in self.running.values() {
                    let _ = runner.send(action.clone());
                }
            }
            setting.clone().apply(&mut next);
            setting.apply(&mut self.cfg);
        }
        let Some(path) = Config::user_path() else {
            return;
        };
        match self.saved.save_changes(&next, &path) {
            Ok(()) => self.saved = next,
            Err(error) => self.toast("cannot save config", Some(error.to_string()), true),
        }
    }

    fn save_key(&self, provider: &str, key: &str) {
        match KeychainStore.set(provider, key) {
            Ok(()) => {
                self.toast(
                    &format!("saved {provider} key"),
                    Some("stored in OS keychain".to_owned()),
                    false,
                );
                self.check_up();
            }
            Err(SecretError::Backend { message, .. }) => {
                self.toast(&format!("{provider} key not saved"), Some(message), true);
            }
        }
    }

    fn list_sessions(&self) {
        if let Some(store) = &self.store {
            list_sessions(store.clone(), self.updates.clone());
        }
    }

    fn report<T>(&self, result: Option<Result<T, ez_core::LogError>>, done: &str, failed: &str) {
        match result {
            Some(Ok(_)) => {
                self.toast(done, None, false);
                self.list_sessions();
            }
            Some(Err(error)) => self.toast(failed, Some(error.to_string()), true),
            None => {}
        }
    }

    fn toast(&self, text: &str, sub: Option<String>, error: bool) {
        let _ = self.updates.send(UiUpdate::Toast {
            text: text.to_owned(),
            sub,
            error,
        });
    }
}
