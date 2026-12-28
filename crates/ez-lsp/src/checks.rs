//! `ez_core::CodeChecks` backed by one language server per configured language.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ez_core::{Checking, CodeChecks};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::findings::{Collected, sort_errors};
use crate::known::{self, ServerSpec};
use crate::process::{ConnectOutcome, Connector, SharedEnv, spawn_real_server};
use crate::requests::WaitOutcome;
use crate::server::Server;
use crate::sync::sync_files;
use crate::{Setup, uri};

enum StartPolicy {
    InitialOnly,
    AllowRestart,
}

enum SlotState {
    Idle,
    Starting(watch::Receiver<bool>),
    Running(Arc<Server>),
    Stopped,
    Missing,
    Exhausted,
}

struct SlotInner {
    state: SlotState,
    restarts: u32,
    timeout_told: bool,
}

struct ServerSlot {
    spec: ServerSpec,
    inner: Mutex<SlotInner>,
}

impl ServerSlot {
    fn lock(&self) -> std::sync::MutexGuard<'_, SlotInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Manager {
    env: Arc<SharedEnv>,
    connector: Connector,
    slots: Vec<Arc<ServerSlot>>,
}

/// Coordinates language servers for one session and implements [`CodeChecks`].
pub struct LanguageServers {
    manager: Arc<Manager>,
}

impl LanguageServers {
    /// Creates the manager, or `None` when the config turns it off or leaves no server.
    pub fn new(setup: Setup) -> Option<Self> {
        Self::with_connector(setup, Box::new(spawn_real_server))
    }

    #[cfg(test)]
    pub(crate) fn with_connector_for_test(setup: Setup, connector: Connector) -> Option<Self> {
        Self::with_connector(setup, connector)
    }

    fn with_connector(setup: Setup, connector: Connector) -> Option<Self> {
        let specs = known::resolve_servers(&setup.lsp, &*setup.tell);
        if specs.is_empty() {
            return None;
        }
        let slots = specs
            .into_iter()
            .map(|spec| {
                Arc::new(ServerSlot {
                    spec,
                    inner: Mutex::new(SlotInner {
                        state: SlotState::Idle,
                        restarts: 0,
                        timeout_told: false,
                    }),
                })
            })
            .collect();
        let env = Arc::new(SharedEnv {
            guests: setup.guests,
            folder: setup.folder,
            env: setup.env,
            wrap: setup.wrap,
            tell: setup.tell,
        });
        Some(Self {
            manager: Arc::new(Manager { env, connector, slots }),
        })
    }
}

impl CodeChecks for LanguageServers {
    fn opened(&self, file: &Path) {
        let Some(slot) = self.manager.slot_for(file) else {
            return;
        };
        let manager = Arc::clone(&self.manager);
        tokio::spawn(async move {
            let _ = manager.begin_start(&slot, StartPolicy::InitialOnly);
        });
    }

    fn touched(&self, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let manager = Arc::clone(&self.manager);
        tokio::spawn(async move {
            let servers = manager.running_servers();
            if servers.is_empty() {
                return;
            }
            let mut exists = Vec::with_capacity(files.len());
            for path in files {
                let present = tokio::fs::try_exists(&path).await.unwrap_or(false);
                exists.push((path, present));
            }
            for server in servers {
                let events: Vec<(PathBuf, u8)> = exists
                    .iter()
                    .map(|(path, present)| {
                        let kind = if !present {
                            3
                        } else if server.is_open(path) {
                            2
                        } else {
                            1
                        };
                        (path.clone(), kind)
                    })
                    .collect();
                server.did_change_watched_files(&events);
            }
        });
    }

    fn check<'a>(&'a self, changed: &'a [PathBuf]) -> Checking<'a> {
        Box::pin(async move {
            let groups = self.manager.group_by_server(changed);
            if groups.is_empty() {
                return Vec::new();
            }
            let mut set = JoinSet::new();
            for (slot, files) in groups {
                let manager = Arc::clone(&self.manager);
                set.spawn(async move { manager.check_server(&slot, &files).await });
            }
            let mut changed_errors = Vec::new();
            let mut other_errors = Vec::new();
            while let Some(joined) = set.join_next().await {
                if let Ok(collected) = joined {
                    changed_errors.extend(collected.changed);
                    other_errors.extend(collected.other);
                }
            }
            sort_errors(&mut changed_errors);
            sort_errors(&mut other_errors);
            changed_errors.extend(other_errors);
            changed_errors
        })
    }
}

enum StartStep {
    Ready(Arc<Server>),
    Wait(watch::Receiver<bool>),
    Unavailable,
}

impl Manager {
    fn slot_for(&self, path: &Path) -> Option<Arc<ServerSlot>> {
        self.slots
            .iter()
            .find(|slot| slot.spec.language_for(path).is_some())
            .cloned()
    }

    fn running_servers(&self) -> Vec<Arc<Server>> {
        self.slots
            .iter()
            .filter_map(|slot| match &slot.lock().state {
                SlotState::Running(server) if server.dead_reason().is_none() => Some(Arc::clone(server)),
                SlotState::Idle
                | SlotState::Starting(_)
                | SlotState::Running(_)
                | SlotState::Stopped
                | SlotState::Missing
                | SlotState::Exhausted => None,
            })
            .collect()
    }

    fn group_by_server(&self, changed: &[PathBuf]) -> Vec<(Arc<ServerSlot>, Vec<PathBuf>)> {
        let mut by_slot: HashMap<usize, Vec<PathBuf>> = HashMap::new();
        for path in changed {
            if uri::relative_path(&self.env.folder, path).is_none() {
                continue;
            }
            let Some(index) = self
                .slots
                .iter()
                .position(|slot| slot.spec.language_for(path).is_some())
            else {
                continue;
            };
            by_slot.entry(index).or_default().push(path.clone());
        }
        by_slot
            .into_iter()
            .map(|(index, files)| (Arc::clone(&self.slots[index]), files))
            .collect()
    }

    fn begin_start(self: &Arc<Self>, slot: &Arc<ServerSlot>, policy: StartPolicy) -> StartStep {
        let mut dead_notice = None;
        let done_tx = {
            let mut inner = slot.lock();
            if let SlotState::Running(server) = &inner.state {
                match server.dead_reason() {
                    None => return StartStep::Ready(Arc::clone(server)),
                    Some(reason) => {
                        dead_notice = Some(reason);
                        inner.state = SlotState::Stopped;
                    }
                }
            }
            match &inner.state {
                SlotState::Running(_) | SlotState::Missing | SlotState::Exhausted => {
                    return StartStep::Unavailable;
                }
                SlotState::Starting(done) => return StartStep::Wait(done.clone()),
                SlotState::Idle => {}
                SlotState::Stopped => {
                    if matches!(policy, StartPolicy::InitialOnly) {
                        return StartStep::Unavailable;
                    }
                    if self.env.guests.tries.is_some_and(|max| inner.restarts >= max) {
                        inner.state = SlotState::Exhausted;
                        return StartStep::Unavailable;
                    }
                    inner.restarts = inner.restarts.saturating_add(1);
                }
            }
            let (tx, rx) = watch::channel(false);
            inner.state = SlotState::Starting(rx);
            tx
        };
        if let Some(reason) = dead_notice {
            self.tell_failure(&slot.spec.name, &reason);
        }
        let done_rx = done_tx.subscribe();
        let starter = Arc::clone(self);
        let target = Arc::clone(slot);
        tokio::spawn(async move {
            starter.run_start(target, done_tx).await;
        });
        StartStep::Wait(done_rx)
    }

    async fn run_start(self: Arc<Self>, slot: Arc<ServerSlot>, done_tx: watch::Sender<bool>) {
        let outcome = (self.connector)(slot.spec.clone(), Arc::clone(&self.env)).await;
        match outcome {
            ConnectOutcome::Ready(server) => {
                slot.lock().state = SlotState::Running(Arc::new(server));
            }
            ConnectOutcome::Missing => {
                slot.lock().state = SlotState::Missing;
                if slot.spec.named_by_user {
                    (self.env.tell)(format!(
                        "{} was not found; code checks go on without it",
                        slot.spec.name
                    ));
                }
            }
            ConnectOutcome::Failed(error) => {
                slot.lock().state = SlotState::Stopped;
                self.tell_failure(&slot.spec.name, &error.to_string());
            }
        }
        let _ = done_tx.send(true);
    }

    async fn ensure_ready(self: &Arc<Self>, slot: &Arc<ServerSlot>, deadline: Option<Instant>) -> Option<Arc<Server>> {
        let mut done = match self.begin_start(slot, StartPolicy::AllowRestart) {
            StartStep::Ready(server) => return Some(server),
            StartStep::Wait(done) => done,
            StartStep::Unavailable => return None,
        };
        loop {
            if *done.borrow() {
                break;
            }
            match deadline {
                Some(limit) => {
                    let left = limit.saturating_duration_since(Instant::now());
                    if left.is_zero() || tokio::time::timeout(left, done.changed()).await.is_err() {
                        self.tell_timeout_once(slot);
                        return None;
                    }
                }
                None => {
                    if done.changed().await.is_err() {
                        break;
                    }
                }
            }
        }
        match &slot.lock().state {
            SlotState::Running(server) => Some(Arc::clone(server)),
            SlotState::Idle
            | SlotState::Starting(_)
            | SlotState::Stopped
            | SlotState::Missing
            | SlotState::Exhausted => None,
        }
    }

    async fn check_server(self: Arc<Self>, slot: &Arc<ServerSlot>, changed: &[PathBuf]) -> Collected {
        let deadline = slot.spec.wait.map(|secs| Instant::now() + Duration::from_secs(secs));
        let Some(server) = self.ensure_ready(slot, deadline).await else {
            return Collected::default();
        };
        let (start_seq, baseline) = server.snapshot(&self.env.folder);
        let targets = sync_files(&server, &slot.spec, &self.env.folder, changed).await;
        if targets.is_empty() {
            return Collected::default();
        }
        match server
            .wait_settled(&self.env.folder, &targets, start_seq, &baseline, deadline)
            .await
        {
            WaitOutcome::Settled(collected) => collected,
            WaitOutcome::TimedOut(collected) => {
                self.tell_timeout_once(slot);
                collected
            }
            WaitOutcome::Dead(reason) => {
                self.handle_dead(slot, &server, &reason);
                Collected::default()
            }
        }
    }

    fn handle_dead(&self, slot: &ServerSlot, server: &Arc<Server>, reason: &str) {
        let mut inner = slot.lock();
        if let SlotState::Running(current) = &inner.state
            && Arc::ptr_eq(current, server)
        {
            inner.state = SlotState::Stopped;
            drop(inner);
            self.tell_failure(&slot.spec.name, reason);
        }
    }

    fn tell_failure(&self, name: &str, reason: &str) {
        (self.env.tell)(format!("{name} {reason}; code checks go on without it"));
    }

    fn tell_timeout_once(&self, slot: &ServerSlot) {
        let mut inner = slot.lock();
        if inner.timeout_told {
            return;
        }
        inner.timeout_told = true;
        drop(inner);
        (self.env.tell)(format!(
            "{} is not done with the project yet; what it finds comes with a later change",
            slot.spec.name
        ));
    }
}

#[cfg(test)]
mod tests;
