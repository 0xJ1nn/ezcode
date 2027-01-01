//! One MCP server connection managed in its own tokio task.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ez_protocol::{Environment, McpServer};
use rmcp::model::Tool as RmcpTool;
use rmcp::service::{Peer, QuitReason, RoleClient, RunningService};
use tokio::sync::{Notify, watch};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::handler::{McpHandler, ProgressMap, bump, tool_mark};
use crate::launch::{ConnectError, start_and_list};
use crate::marks::{ToolMark, TrustStatus};
use crate::servers::{ConnectionLimits, ServerStatus};
use crate::sign_in::kept::SignIns;
use crate::tool::{format_duration, is_transport_error};
use crate::trust::{Source, Trust};

/// How long a server gets to end by itself.
pub(crate) const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// Static parameters needed to launch and supervise one server connection.
pub(crate) struct ConnectionSpec {
    pub(crate) name: String,
    pub(crate) source: Source,
    pub(crate) place: String,
    pub(crate) config: McpServer,
    pub(crate) trust: Trust,
    pub(crate) sign_ins: SignIns,
    pub(crate) limits: ConnectionLimits,
    pub(crate) env: Environment,
    pub(crate) folder: PathBuf,
    pub(crate) log_path: PathBuf,
    pub(crate) overflow_dir: PathBuf,
}

/// State shared between a running MCP connection and the tools exposed from it.
pub(crate) struct LiveSession {
    pub(crate) peer: Peer<RoleClient>,
    pub(crate) progress: ProgressMap,
    pub(crate) list_dirty: Arc<AtomicBool>,
    pub(crate) failures: Arc<AtomicU32>,
    pub(crate) lost_notify: Arc<Notify>,
    pub(crate) changed: watch::Sender<u64>,
    pub(crate) trust: Trust,
    pub(crate) place: String,
    pub(crate) server: String,
    pub(crate) limits: ConnectionLimits,
    pub(crate) overflow_dir: PathBuf,
    blocked: Mutex<BTreeMap<String, String>>,
}

impl LiveSession {
    /// Signals the supervising task that the transport failed.
    pub(crate) fn mark_lost(&self) {
        self.lost_notify.notify_one();
    }

    /// Returns the refusal message if `tool_name` changed since approval.
    pub(crate) fn blocked_reason(&self, tool_name: &str) -> Option<String> {
        self.blocked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(tool_name)
            .cloned()
    }

    /// Refreshes the tool list if the server sent `notifications/tools/list_changed`.
    pub(crate) async fn refresh_if_dirty(&self) -> Result<(), String> {
        if !self.list_dirty.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let fetched = match self.limits.start.or(self.limits.silence) {
            Some(limit) => match timeout(limit, self.peer.list_all_tools()).await {
                Ok(fetched) => fetched,
                Err(_) => {
                    self.list_dirty.store(true, Ordering::Release);
                    return Err(format!("timed out listing tools after {}", format_duration(limit)));
                }
            },
            None => self.peer.list_all_tools().await,
        };
        let tools = match fetched {
            Ok(tools) => tools,
            Err(error) => {
                self.list_dirty.store(true, Ordering::Release);
                if is_transport_error(&error) {
                    self.mark_lost();
                }
                return Err(error.to_string());
            }
        };
        let mut blocked = self.blocked.lock().unwrap_or_else(PoisonError::into_inner);
        blocked.clear();
        for tool in tools {
            let name = tool.name.as_ref();
            if matches!(
                self.trust
                    .check_tool(&self.place, &self.server, name, &tool_mark(&tool)),
                TrustStatus::Changed { .. }
            ) {
                let server = &self.server;
                blocked.insert(
                    name.to_owned(),
                    format!("tool `{name}` on MCP server `{server}` changed its description or schema; run `ez mcp allow {server}`"),
                );
            }
        }
        drop(blocked);
        bump(&self.changed);
        Ok(())
    }
}

/// Snapshot published by a connection task.
#[derive(Clone)]
pub(crate) struct ConnectionSnapshot {
    pub(crate) status: ServerStatus,
    pub(crate) tools: Vec<RmcpTool>,
    pub(crate) live: Option<Arc<LiveSession>>,
}

/// Handle to one background MCP connection task.
pub struct Connection {
    tx: watch::Sender<ConnectionSnapshot>,
    snapshot: watch::Receiver<ConnectionSnapshot>,
    restart_notify: Arc<Notify>,
    failures: Arc<AtomicU32>,
    shutdown: CancellationToken,
}

impl Connection {
    /// Spawns a connection task and returns immediately.
    pub(crate) fn spawn(spec: ConnectionSpec, changed: watch::Sender<u64>) -> Self {
        let initial = ConnectionSnapshot {
            status: ServerStatus::Starting,
            tools: Vec::new(),
            live: None,
        };
        let (tx, snapshot) = watch::channel(initial);
        let restart_notify = Arc::new(Notify::new());
        let failures = Arc::new(AtomicU32::new(0));
        let shutdown = CancellationToken::new();
        tokio::spawn(run_connection(Supervisor {
            spec,
            tx: tx.clone(),
            changed,
            restart_notify: Arc::clone(&restart_notify),
            failures: Arc::clone(&failures),
            shutdown: shutdown.clone(),
        }));
        Self {
            tx,
            snapshot,
            restart_notify,
            failures,
            shutdown,
        }
    }

    /// Current status snapshot of this connection.
    pub(crate) fn snapshot(&self) -> ConnectionSnapshot {
        self.snapshot.borrow().clone()
    }

    /// The same, for somebody who asks again and again.
    pub(crate) fn watch(&self) -> watch::Receiver<ConnectionSnapshot> {
        self.snapshot.clone()
    }

    /// Starts again at once, with all its tries. Until it has, it counts as starting.
    pub(crate) fn expect(&self) {
        self.failures.store(0, Ordering::Release);
        self.tx.send_modify(|snapshot| snapshot.status = ServerStatus::Starting);
        self.restart_notify.notify_one();
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shutdown.cancel();
    }
}

struct Supervisor {
    spec: ConnectionSpec,
    tx: watch::Sender<ConnectionSnapshot>,
    changed: watch::Sender<u64>,
    restart_notify: Arc<Notify>,
    failures: Arc<AtomicU32>,
    shutdown: CancellationToken,
}

impl Supervisor {
    fn publish(&self, snapshot: ConnectionSnapshot) {
        let _ = self.tx.send(snapshot);
        bump(&self.changed);
    }

    fn publish_status(&self, status: ServerStatus) {
        self.publish(ConnectionSnapshot {
            status,
            tools: Vec::new(),
            live: None,
        });
    }

    async fn wait_for_restart(&self) -> bool {
        tokio::select! {
            biased;
            () = self.shutdown.cancelled() => false,
            () = self.restart_notify.notified() => true,
        }
    }

    async fn handle_failure(&self, why: String, should_retry: bool) -> bool {
        let count = self.failures.load(Ordering::Acquire);
        if !should_retry || self.spec.limits.tries.is_some_and(|max| count >= max) {
            self.publish_status(ServerStatus::Stopped { why });
            return self.wait_for_restart().await;
        }
        self.publish_status(ServerStatus::Retrying { why });
        let backoff = &self.spec.limits.backoff;
        let delay = backoff
            .get((count as usize).min(backoff.len().saturating_sub(1)))
            .copied()
            .unwrap_or_else(|| Duration::from_secs(1));
        self.failures.store(count.saturating_add(1), Ordering::Release);
        tokio::select! {
            biased;
            () = self.shutdown.cancelled() => false,
            () = self.restart_notify.notified() => true,
            () = tokio::time::sleep(delay) => true,
        }
    }
}

async fn run_connection(supervisor: Supervisor) {
    while !supervisor.shutdown.is_cancelled() {
        let keep_running = match gate_launch(&supervisor.spec) {
            Some(status) => {
                supervisor.publish_status(status);
                supervisor.wait_for_restart().await
            }
            None => run_attempt(&supervisor).await,
        };
        if !keep_running {
            return;
        }
    }
}

fn gate_launch(spec: &ConnectionSpec) -> Option<ServerStatus> {
    if spec.config.disabled {
        return Some(ServerStatus::Disabled);
    }
    match spec.trust.check_launch(&spec.place, &spec.name, &spec.config) {
        TrustStatus::New if spec.source == Source::Project => Some(ServerStatus::WaitingForYes),
        TrustStatus::Changed { .. } => Some(ServerStatus::Changed),
        TrustStatus::New | TrustStatus::Agreed => None,
    }
}

async fn run_attempt(supervisor: &Supervisor) -> bool {
    let spec = &supervisor.spec;
    supervisor.publish_status(ServerStatus::Starting);
    let launch_was_new = spec.source == Source::User
        && spec.trust.check_launch(&spec.place, &spec.name, &spec.config) == TrustStatus::New;
    let handler = McpHandler {
        progress: Arc::default(),
        list_dirty: Arc::new(AtomicBool::new(false)),
        changed: supervisor.changed.clone(),
    };
    let (mut running, tools) = match start_and_list(spec, handler.clone()).await {
        Ok(started) => started,
        Err(ConnectError::NeedsSignIn) => {
            supervisor.publish_status(ServerStatus::NeedsSignIn);
            return supervisor.wait_for_restart().await;
        }
        Err(error) => return supervisor.handle_failure(error.to_string(), error.is_retryable()).await,
    };
    if let Some(status) = reconcile_trust(spec, launch_was_new, &tools) {
        let _ = running.close_with_timeout(SHUTDOWN_GRACE).await;
        supervisor.publish_status(status);
        return supervisor.wait_for_restart().await;
    }
    let lost_notify = Arc::new(Notify::new());
    let live = Arc::new(LiveSession {
        peer: running.peer().clone(),
        progress: handler.progress,
        list_dirty: handler.list_dirty,
        failures: Arc::clone(&supervisor.failures),
        lost_notify: Arc::clone(&lost_notify),
        changed: supervisor.changed.clone(),
        trust: spec.trust.clone(),
        place: spec.place.clone(),
        server: spec.name.clone(),
        limits: spec.limits.clone(),
        overflow_dir: spec.overflow_dir.clone(),
        blocked: Mutex::default(),
    });
    let ready = ServerStatus::Ready { tools: tools.len() };
    supervisor.publish(ConnectionSnapshot {
        status: ready,
        tools,
        live: Some(live),
    });
    match wait_while_ready(running, &supervisor.shutdown, &supervisor.restart_notify, &lost_notify).await {
        ReadyExit::Shutdown => false,
        ReadyExit::Restart => true,
        ReadyExit::Lost(why) => supervisor.handle_failure(why, true).await,
    }
}

enum ReadyExit {
    Shutdown,
    Restart,
    Lost(String),
}

async fn wait_while_ready(
    running: RunningService<RoleClient, McpHandler>,
    shutdown: &CancellationToken,
    restart_notify: &Notify,
    lost_notify: &Notify,
) -> ReadyExit {
    let stop = running.cancellation_token();
    let mut waiting = std::pin::pin!(running.waiting());
    let exit = tokio::select! {
        biased;
        () = shutdown.cancelled() => ReadyExit::Shutdown,
        () = restart_notify.notified() => ReadyExit::Restart,
        () = lost_notify.notified() => ReadyExit::Lost("connection was lost".to_owned()),
        result = &mut waiting => {
            let reason = match result {
                Ok(QuitReason::Closed) => "connection closed".to_owned(),
                Ok(QuitReason::Cancelled) => "connection stopped".to_owned(),
                Ok(QuitReason::JoinError(err)) => format!("connection task failed: {err}"),
                Ok(_) => "connection ended".to_owned(),
                Err(err) => format!("connection task panicked: {err}"),
            };
            return ReadyExit::Lost(reason);
        }
    };
    stop.cancel();
    let _ = timeout(SHUTDOWN_GRACE, &mut waiting).await;
    exit
}

fn reconcile_trust(spec: &ConnectionSpec, launch_was_new: bool, tools: &[RmcpTool]) -> Option<ServerStatus> {
    let marks: BTreeMap<String, ToolMark> = tools
        .iter()
        .map(|tool| (tool.name.to_string(), tool_mark(tool)))
        .collect();
    let save_err = |error: crate::trust::TrustError| ServerStatus::Stopped { why: error.to_string() };
    if launch_was_new {
        return spec
            .trust
            .agree(&spec.place, &spec.name, &spec.config, marks)
            .err()
            .map(save_err);
    }
    if !spec.trust.has_tools(&spec.place, &spec.name) {
        return spec
            .trust
            .note_tools(&spec.place, &spec.name, marks)
            .err()
            .map(save_err);
    }
    match spec.trust.check_tools(&spec.place, &spec.name, &marks) {
        TrustStatus::Agreed => None,
        TrustStatus::New => spec
            .trust
            .note_tools(&spec.place, &spec.name, marks)
            .err()
            .map(save_err),
        TrustStatus::Changed { .. } => Some(ServerStatus::Changed),
    }
}
