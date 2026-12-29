use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ez_protocol::{Environment, Guests, LanguageServer, Lsp};
use serde_json::{Value, json};
use tokio::io::{BufReader, ReadHalf, WriteHalf};
use tokio::sync::mpsc;

use super::LanguageServers;
use crate::known::ServerSpec;
use crate::message::{self, MessageError};
use crate::process::{ConnectFuture, ConnectOutcome, SharedEnv};
use crate::requests::ServerConfig;
use crate::server::Server;
use crate::{Launch, Setup, uri};

pub(super) struct FakeConn {
    reader: BufReader<ReadHalf<tokio::io::DuplexStream>>,
    writer: WriteHalf<tokio::io::DuplexStream>,
    queued: Vec<Value>,
}

impl FakeConn {
    pub(super) fn new(stream: tokio::io::DuplexStream) -> Self {
        let (sr, sw) = tokio::io::split(stream);
        Self {
            reader: BufReader::new(sr),
            writer: sw,
            queued: Vec::new(),
        }
    }

    pub(super) async fn read_msg(&mut self) -> Result<Value, MessageError> {
        message::read_message(&mut self.reader).await
    }

    pub(super) async fn write_msg(&mut self, value: &Value) -> Result<(), MessageError> {
        message::write_message(&mut self.writer, value).await
    }

    pub(super) async fn handshake(&mut self, caps: Value) -> Result<Value, MessageError> {
        let init = self.read_msg().await?;
        let id = init.get("id").cloned().unwrap_or(json!(1));
        self.write_msg(&json!({ "jsonrpc": "2.0", "id": id, "result": { "capabilities": caps } }))
            .await?;
        let _initialized = self.read_msg().await?;
        Ok(init)
    }

    pub(super) async fn next_method(&mut self, target: &str) -> Result<Value, MessageError> {
        if let Some(pos) = self
            .queued
            .iter()
            .position(|msg| msg.get("method").and_then(Value::as_str) == Some(target))
        {
            return Ok(self.queued.remove(pos));
        }
        loop {
            let msg = self.read_msg().await?;
            if msg.get("method").and_then(Value::as_str) == Some(target) {
                return Ok(msg);
            }
            self.queued.push(msg);
        }
    }

    pub(super) async fn next_id(&mut self, target_id: u64) -> Result<Value, MessageError> {
        let matches =
            |msg: &Value| msg.get("method").is_none() && msg.get("id").and_then(Value::as_u64) == Some(target_id);
        if let Some(pos) = self.queued.iter().position(matches) {
            return Ok(self.queued.remove(pos));
        }
        loop {
            let msg = self.read_msg().await?;
            if matches(&msg) {
                return Ok(msg);
            }
            self.queued.push(msg);
        }
    }
}

pub(super) fn make_temp_dir(label: &str) -> Result<PathBuf, std::io::Error> {
    let dir = std::env::temp_dir().join(format!("ez-lsp-checks-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub(super) fn diag(line: u32, col: u32, severity: Option<u64>, message: &str) -> Value {
    let mut obj = json!({
        "range": { "start": { "line": line, "character": col }, "end": { "line": line, "character": col + 1 } },
        "message": message,
        "source": "rustc",
        "code": "E0308"
    });
    if let Some(sev) = severity
        && let Some(map) = obj.as_object_mut()
    {
        map.insert("severity".to_owned(), json!(sev));
    }
    obj
}

pub(super) fn publish_msg(path: &Path, version: Option<i64>, diagnostics: Vec<Value>) -> Value {
    let mut params = json!({
        "uri": uri::path_to_uri(path),
        "diagnostics": diagnostics
    });
    if let Some(ver) = version
        && let Some(map) = params.as_object_mut()
    {
        map.insert("version".to_owned(), json!(ver));
    }
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": params
    })
}

/// The checks, the servers they start, and what the user was told.
type Harness = (
    LanguageServers,
    mpsc::UnboundedReceiver<FakeConn>,
    Arc<Mutex<Vec<String>>>,
);

pub(super) fn build_harness(
    folder: &Path,
    rust_server: LanguageServer,
    guests: Guests,
) -> Result<Harness, &'static str> {
    let (conn_tx, conn_rx) = mpsc::unbounded_channel();
    let told = Arc::new(Mutex::new(Vec::new()));
    let told_ref = Arc::clone(&told);
    let lsp = Lsp::Named(BTreeMap::from([("rust".to_owned(), rust_server)]));
    let setup = Setup {
        lsp,
        guests,
        folder: folder.to_path_buf(),
        env: Environment::default(),
        wrap: Box::new(|launch: Launch| launch),
        tell: Box::new(move |line| {
            told_ref.lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }),
    };
    let connector = Box::new(move |spec: ServerSpec, env: Arc<SharedEnv>| {
        let tx = conn_tx.clone();
        Box::pin(async move {
            let (client_io, server_io) = tokio::io::duplex(64 * 1024);
            let (cr, cw) = tokio::io::split(client_io);
            let _ = tx.send(FakeConn::new(server_io));
            let config = ServerConfig {
                folder: env.folder.clone(),
                options: spec.options,
                start_limit: env.guests.start.map(std::time::Duration::from_secs),
            };
            match Server::connect(cr, cw, config, None).await {
                Ok(server) => ConnectOutcome::Ready(Arc::new(server)),
                Err(error) => ConnectOutcome::Failed(error),
            }
        }) as ConnectFuture
    });
    let checks = LanguageServers::with_connector_for_test(setup, connector).ok_or("expected server")?;
    Ok((checks, conn_rx, told))
}

pub(super) fn told_lines(told: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    told.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
