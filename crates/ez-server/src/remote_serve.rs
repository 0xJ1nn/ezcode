//! Opt-in remote WebSocket listener bridging authenticated phones to the live `Host`.

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ez_core::KeychainStore;
use ez_protocol::{Config, Environment, PairCommand, PairResponse, RemoteEnvelope, Start};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::host::{Host, Msg, WindowId};
use crate::remote_pair::{PairRegistry, send_envelope};
use crate::remote_ws::{read_text, write_close};

/// Default loopback bind address when `ez pair` starts the opt-in remote listener without `--bind`.
const DEFAULT_BIND: &str = "127.0.0.1:0";

struct ActiveListener {
    addr: SocketAddr,
    stop: CancellationToken,
    task: JoinHandle<()>,
}

/// Manages the opt-in remote WebSocket listener for one `ez-server` process. Off by default.
#[derive(Clone)]
pub(crate) struct RemoteGate {
    registry: PairRegistry,
    msgs: mpsc::UnboundedSender<Msg>,
    windows: Arc<AtomicU64>,
    listener: Arc<Mutex<Option<ActiveListener>>>,
}

impl RemoteGate {
    /// Creates an idle remote gate (opens no TCP port until explicitly asked).
    pub(crate) fn new(msgs: mpsc::UnboundedSender<Msg>, windows: Arc<AtomicU64>) -> Self {
        let host_name = host_display_name();
        let registry = PairRegistry::new(Arc::new(KeychainStore), host_name);
        Self {
            registry,
            msgs,
            windows,
            listener: Arc::new(Mutex::new(None)),
        }
    }

    /// Executes a local `ez pair` control command.
    pub(crate) async fn handle(&self, command: PairCommand) -> PairResponse {
        match command {
            PairCommand::Start { bind, host } => self.start_pairing(bind, host).await,
            PairCommand::List => match self.registry.list_devices() {
                Ok(devices) => PairResponse::Devices { devices },
                Err(error) => PairResponse::Error {
                    message: error.to_string(),
                },
            },
            PairCommand::Revoke { device_id } => match self.registry.revoke_device(&device_id) {
                Ok(removed) => PairResponse::Revoked { device_id, removed },
                Err(error) => PairResponse::Error {
                    message: error.to_string(),
                },
            },
        }
    }

    /// Stops the remote TCP listener if it was opened.
    pub(crate) async fn shutdown(&self) {
        let active = self.listener.lock().await.take();
        if let Some(active) = active {
            active.stop.cancel();
            active.task.abort();
            let _ = active.task.await;
        }
        let _ = self.msgs.send(Msg::RemoteOpen(false));
    }

    async fn start_pairing(&self, bind: Option<String>, host: Option<String>) -> PairResponse {
        let addr = match self.ensure_listening(bind.as_deref()).await {
            Ok(addr) => addr,
            Err(error) => {
                return PairResponse::Error {
                    message: format!("could not open remote listener: {error}"),
                };
            }
        };
        let advertised = host.unwrap_or_else(|| advertise_host(addr));
        let payload = self.registry.start_pairing(advertised, addr.port());
        let uri = payload.to_uri();
        PairResponse::Started { payload, uri }
    }

    async fn ensure_listening(&self, requested_bind: Option<&str>) -> io::Result<SocketAddr> {
        let mut guard = self.listener.lock().await;
        if let Some(active) = guard.as_ref() {
            return Ok(active.addr);
        }
        let bind_addr = requested_bind.unwrap_or(DEFAULT_BIND);
        let tcp = TcpListener::bind(bind_addr).await?;
        let addr = tcp.local_addr()?;
        let stop = CancellationToken::new();
        let task = spawn_accept_loop(
            tcp,
            self.registry.clone(),
            self.msgs.clone(),
            Arc::clone(&self.windows),
            stop.clone(),
        );
        let _ = self.msgs.send(Msg::RemoteOpen(true));
        *guard = Some(ActiveListener { addr, stop, task });
        Ok(addr)
    }
}

/// Standalone live remote server + `Host` handle for integration tests and embedded callers.
pub struct RemoteServer {
    /// Bound TCP address serving `/v1/mobile/ws`.
    pub addr: SocketAddr,
    /// Pairing registry controlling codes, tokens, and live revocation.
    pub registry: PairRegistry,
    msgs: mpsc::UnboundedSender<Msg>,
    stop: CancellationToken,
    accept_task: JoinHandle<()>,
    host_task: JoinHandle<()>,
}

impl RemoteServer {
    /// Binds a real WebSocket listener on `bind` connected to a live [`Host`] backed by `registry`.
    pub async fn bind(bind: &str, registry: PairRegistry) -> io::Result<Self> {
        let tcp = TcpListener::bind(bind).await?;
        let addr = tcp.local_addr()?;
        let (msgs, inbox) = mpsc::unbounded_channel();
        let _ = msgs.send(Msg::RemoteOpen(true));
        let windows = Arc::new(AtomicU64::new(1));
        let stop = CancellationToken::new();
        let accept_task = spawn_accept_loop(tcp, registry.clone(), msgs.clone(), windows, stop.clone());
        let host_own = msgs.clone();
        let host_task = tokio::spawn(async move {
            let _ = Host::new(host_own, None).run(inbox).await;
        });
        Ok(Self {
            addr,
            registry,
            msgs,
            stop,
            accept_task,
            host_task,
        })
    }

    /// Cleanly stops the WebSocket listener and its background host.
    pub async fn shutdown(self) {
        self.stop.cancel();
        self.accept_task.abort();
        let _ = self.accept_task.await;
        let _ = self.msgs.send(Msg::Stop);
        let _ = self.host_task.await;
    }
}

fn spawn_accept_loop(
    tcp: TcpListener,
    registry: PairRegistry,
    msgs: mpsc::UnboundedSender<Msg>,
    windows: Arc<AtomicU64>,
    stop: CancellationToken,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                accepted = tcp.accept() => match accepted {
                    Ok((stream, _)) => {
                        let reg = registry.clone();
                        let tx = msgs.clone();
                        let win_ids = Arc::clone(&windows);
                        tokio::spawn(async move {
                            serve_client(stream, reg, tx, win_ids).await;
                        });
                    }
                    Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
                }
            }
        }
    })
}

async fn serve_client(
    mut stream: TcpStream,
    registry: PairRegistry,
    msgs: mpsc::UnboundedSender<Msg>,
    windows: Arc<AtomicU64>,
) {
    let Ok((_device_id, live)) = registry.authenticate_socket(&mut stream).await else {
        return;
    };
    if live.is_cancelled() {
        let _ = write_close(&mut stream).await;
        return;
    }
    let window_id: WindowId = windows.fetch_add(1, Ordering::Relaxed);
    let (updates_tx, mut updates_rx) = mpsc::unbounded_channel();
    let start = Start {
        cfg: Config::default(),
        saved: Config::default(),
        cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        env: Environment::current(),
        opens_left: false,
        no_agents_md: false,
        reads_files: true,
    };
    if msgs.send(Msg::Join(window_id, Box::new(start), updates_tx)).is_err() {
        let _ = write_close(&mut stream).await;
        return;
    }
    run_bridge(&mut stream, window_id, &msgs, &mut updates_rx, &live).await;
    let _ = msgs.send(Msg::Leave(window_id));
}

async fn run_bridge(
    stream: &mut TcpStream,
    window_id: WindowId,
    msgs: &mpsc::UnboundedSender<Msg>,
    updates_rx: &mut mpsc::UnboundedReceiver<ez_protocol::UiUpdate>,
    live: &CancellationToken,
) {
    loop {
        tokio::select! {
            biased;
            _ = live.cancelled() => {
                let _ = write_close(stream).await;
                break;
            }
            Some(update) = updates_rx.recv() => {
                let env = RemoteEnvelope::Update { update };
                if send_envelope(stream, &env).await.is_err() {
                    break;
                }
            }
            incoming = read_text(stream) => match incoming {
                Ok(Some(text)) => {
                    if !handle_frame(stream, window_id, msgs, &text).await {
                        break;
                    }
                }
                Ok(None) | Err(_) => break,
            }
        }
    }
}

async fn handle_frame(
    stream: &mut TcpStream,
    window_id: WindowId,
    msgs: &mpsc::UnboundedSender<Msg>,
    text: &str,
) -> bool {
    let env: RemoteEnvelope = match serde_json::from_str(text) {
        Ok(env) => env,
        Err(error) => {
            let err = RemoteEnvelope::Error {
                message: format!("invalid remote message: {error}"),
            };
            return send_envelope(stream, &err).await.is_ok();
        }
    };
    match env {
        RemoteEnvelope::Ping => send_envelope(stream, &RemoteEnvelope::Pong).await.is_ok(),
        RemoteEnvelope::Pong => true,
        RemoteEnvelope::Action { action } => msgs.send(Msg::Act(window_id, action)).is_ok(),
        _ => {
            let err = RemoteEnvelope::Error {
                message: "unexpected message after authentication".to_owned(),
            };
            send_envelope(stream, &err).await.is_ok()
        }
    }
}

fn advertise_host(addr: SocketAddr) -> String {
    if addr.ip().is_unspecified() {
        "127.0.0.1".to_owned()
    } else {
        addr.ip().to_string()
    }
}

/// Best-effort computer name shown to the phone when pairing.
pub fn host_display_name() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "ezcode-host".to_owned())
}
