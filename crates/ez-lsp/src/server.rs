//! One running language server: handshake, request replies, and background reading and writing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ez_protocol::Environment;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::Launch;
use crate::dispatch::{spawn_reader, spawn_writer};
use crate::findings::{Findings, QUIET, WaitTarget};
use crate::last_words::LastWords;
use crate::message::MessageError;
use crate::process::{ProcessGuard, spawn_process};
use crate::requests::{
    ServerConfig, ServerError, WaitOutcome, diagnostic_pull_request, did_change_note, did_open_note, initialize_request,
};
use crate::uri;

pub(crate) struct OpenDoc {
    uri: String,
    pub(crate) version: i64,
    text: String,
}

pub(crate) struct Inner {
    pub(crate) findings: Findings,
    pub(crate) open_docs: BTreeMap<PathBuf, OpenDoc>,
    pub(crate) pending_pulls: HashMap<u64, (PathBuf, Arc<AtomicBool>)>,
    pub(crate) init_waiter: Option<(u64, oneshot::Sender<Result<Value, String>>)>,
    next_id: u64,
    has_pull: bool,
    dead: Option<String>,
}

pub(crate) struct Shared {
    inner: Mutex<Inner>,
    changed: watch::Sender<u64>,
    write_tx: mpsc::UnboundedSender<Value>,
    pub(crate) root_uri: String,
    pub(crate) folder_name: String,
    pub(crate) options: Option<Value>,
    words: Option<LastWords>,
}

impl Shared {
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn notify(&self) {
        self.changed.send_modify(|tick| *tick = tick.wrapping_add(1));
    }

    pub(crate) fn send(&self, msg: Value) {
        let _ = self.write_tx.send(msg);
    }

    /// Notes that the server has ended, with what it said last.
    pub(crate) async fn end(&self, error: &MessageError) {
        let words = match &self.words {
            Some(words) => words.of_the_end().await,
            None => None,
        };
        self.mark_dead(match words {
            Some(words) => format!("{error}: {words}"),
            None => error.to_string(),
        });
    }

    fn mark_dead(&self, reason: String) {
        {
            let mut inner = self.lock();
            if inner.dead.is_some() {
                return;
            }
            inner.dead = Some(reason);
            for (_, (_, done)) in inner.pending_pulls.drain() {
                done.store(true, Ordering::Release);
            }
            // Dropping the init waiter wakes `finish_handshake` with `ServerError::Closed`.
            inner.init_waiter.take();
        }
        self.notify();
    }
}

/// Handle to one live language server backed by independent reader and writer tasks.
pub(crate) struct Server {
    shared: Arc<Shared>,
    reader_task: JoinHandle<()>,
    writer_task: JoinHandle<()>,
    _process: Option<ProcessGuard>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.reader_task.abort();
        self.writer_task.abort();
    }
}

impl Server {
    /// Spawns a real language server process and completes the LSP handshake.
    pub(crate) async fn spawn(
        launch: Launch,
        config: ServerConfig,
        env: &Environment,
        entry_env: &BTreeMap<String, String>,
    ) -> Result<Self, ServerError> {
        let (stdout, stdin, guard) = spawn_process(launch, &config.folder, env, entry_env)?;
        Self::connect(stdout, stdin, config, Some(guard)).await
    }

    /// Connects to an already open reader/writer pair and completes the LSP handshake.
    pub(crate) async fn connect<R, W>(
        reader: R,
        writer: W,
        config: ServerConfig,
        process: Option<ProcessGuard>,
    ) -> Result<Self, ServerError>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let root_uri = uri::path_to_uri(&config.folder);
        let folder_name = config
            .folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| config.folder.to_string_lossy().into_owned());
        let (changed_tx, _) = watch::channel(0_u64);
        let (write_tx, write_rx) = mpsc::unbounded_channel();
        let (init_tx, init_rx) = oneshot::channel();
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                findings: Findings::new(),
                open_docs: BTreeMap::new(),
                pending_pulls: HashMap::new(),
                init_waiter: Some((1, init_tx)),
                next_id: 2,
                has_pull: false,
                dead: None,
            }),
            changed: changed_tx,
            write_tx,
            root_uri: root_uri.clone(),
            folder_name: folder_name.clone(),
            options: config.options.clone(),
            words: process.as_ref().and_then(ProcessGuard::last_words),
        });
        let writer_task = spawn_writer(writer, write_rx, Arc::clone(&shared));
        let reader_task = spawn_reader(reader, Arc::clone(&shared));
        let server = Self {
            shared,
            reader_task,
            writer_task,
            _process: process,
        };
        server
            .shared
            .send(initialize_request(&root_uri, &folder_name, config.options.as_ref()));
        finish_handshake(&server, init_rx, config.start_limit).await?;
        Ok(server)
    }

    pub(crate) fn dead_reason(&self) -> Option<String> {
        self.shared.lock().dead.clone()
    }

    pub(crate) fn open_paths(&self) -> Vec<PathBuf> {
        self.shared.lock().open_docs.keys().cloned().collect()
    }

    pub(crate) fn is_open(&self, path: &Path) -> bool {
        self.shared.lock().open_docs.contains_key(path)
    }

    pub(crate) fn open_version(&self, path: &Path) -> Option<i64> {
        self.shared.lock().open_docs.get(path).map(|doc| doc.version)
    }

    pub(crate) fn snapshot(&self, folder: &Path) -> (u64, HashSet<(String, String)>) {
        let mut inner = self.shared.lock();
        inner.findings.touch_activity();
        (inner.findings.seq(), inner.findings.baseline(folder))
    }

    pub(crate) fn did_open(&self, path: &Path, language_id: &str, text: String) {
        let doc_uri = uri::path_to_uri(path);
        self.shared.lock().open_docs.insert(
            path.to_path_buf(),
            OpenDoc {
                uri: doc_uri.clone(),
                version: 1,
                text: text.clone(),
            },
        );
        self.shared.send(did_open_note(&doc_uri, language_id, &text));
    }

    pub(crate) fn sync_change(&self, path: &Path, new_text: String) {
        let (doc_uri, version) = {
            let mut inner = self.shared.lock();
            let Some(doc) = inner.open_docs.get_mut(path) else {
                return;
            };
            if doc.text == new_text {
                return;
            }
            doc.version += 1;
            doc.text = new_text.clone();
            let version = doc.version;
            let doc_uri = doc.uri.clone();
            inner.findings.clear_stale_published(path, version);
            (doc_uri, version)
        };
        self.shared.send(did_change_note(&doc_uri, version, &new_text));
    }

    pub(crate) fn did_close(&self, path: &Path) {
        let removed = {
            let mut inner = self.shared.lock();
            inner.findings.clear_file(path);
            inner.open_docs.remove(path)
        };
        if let Some(doc) = removed {
            self.shared.send(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didClose",
                "params": { "textDocument": { "uri": doc.uri } }
            }));
        }
    }

    pub(crate) fn did_change_watched_files(&self, events: &[(PathBuf, u8)]) {
        if events.is_empty() {
            return;
        }
        let changes: Vec<Value> = events
            .iter()
            .map(|(path, kind)| json!({ "uri": uri::path_to_uri(path), "type": kind }))
            .collect();
        self.shared.send(json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": { "changes": changes }
        }));
    }

    pub(crate) fn save_and_pull(&self, path: &Path) -> Option<Arc<AtomicBool>> {
        let doc_uri = uri::path_to_uri(path);
        self.shared.send(json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didSave",
            "params": { "textDocument": { "uri": doc_uri } }
        }));
        let (id, prev, done) = {
            let mut inner = self.shared.lock();
            if !inner.has_pull {
                return None;
            }
            let id = inner.next_id;
            inner.next_id += 1;
            let done = Arc::new(AtomicBool::new(false));
            inner.pending_pulls.insert(id, (path.to_path_buf(), Arc::clone(&done)));
            (id, inner.findings.previous_result_id(path), done)
        };
        self.shared.send(diagnostic_pull_request(id, &doc_uri, prev));
        Some(done)
    }

    pub(crate) async fn wait_settled(
        &self,
        folder: &Path,
        targets: &[WaitTarget],
        start_seq: u64,
        baseline: &HashSet<(String, String)>,
        deadline: Option<Instant>,
    ) -> WaitOutcome {
        let mut rx = self.shared.changed.subscribe();
        loop {
            let quiet_at = {
                let inner = self.shared.lock();
                if let Some(reason) = &inner.dead {
                    return WaitOutcome::Dead(reason.clone());
                }
                let ready =
                    targets.iter().all(|t| inner.findings.is_answered(t, start_seq)) && !inner.findings.is_busy();
                if ready {
                    let until = inner.findings.last_activity() + QUIET;
                    if Instant::now() >= until {
                        return WaitOutcome::Settled(inner.findings.collect(folder, targets, start_seq, baseline));
                    }
                    Some(until)
                } else {
                    None
                }
            };
            if let Some(limit) = deadline
                && Instant::now() >= limit
            {
                return WaitOutcome::TimedOut(
                    self.shared
                        .lock()
                        .findings
                        .collect(folder, targets, start_seq, baseline),
                );
            }
            tokio::select! {
                _ = rx.changed() => {}
                () = sleep_until_opt(quiet_at), if quiet_at.is_some() => {}
                () = sleep_until_opt(deadline), if deadline.is_some() => {
                    return WaitOutcome::TimedOut(
                        self.shared.lock().findings.collect(folder, targets, start_seq, baseline),
                    );
                }
            }
        }
    }
}

async fn finish_handshake(
    server: &Server,
    init_rx: oneshot::Receiver<Result<Value, String>>,
    start_limit: Option<Duration>,
) -> Result<(), ServerError> {
    let handshake = async {
        let reply = init_rx.await.map_err(|_| {
            ServerError::Closed(
                server
                    .dead_reason()
                    .unwrap_or_else(|| "closed the connection".to_owned()),
            )
        })?;
        let result = reply.map_err(ServerError::Handshake)?;
        let has_pull = result
            .get("capabilities")
            .and_then(|caps| caps.get("diagnosticProvider"))
            .is_some_and(|val| val.is_object() || val.as_bool() == Some(true));
        server.shared.lock().has_pull = has_pull;
        server
            .shared
            .send(json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
        Ok(())
    };
    match start_limit {
        Some(limit) => tokio::time::timeout(limit, handshake)
            .await
            .map_err(|_| ServerError::StartTimeout(limit))?,
        None => handshake.await,
    }
}

async fn sleep_until_opt(instant: Option<Instant>) {
    if let Some(target) = instant {
        tokio::time::sleep_until(target).await;
    }
}
