//! Background reader and writer tasks and incoming JSON-RPC message dispatch.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::message;
use crate::requests::reply_to_request;
use crate::server::Shared;
use crate::uri;

/// Spawns the writer task so sending never blocks reading.
pub(crate) fn spawn_writer<W: AsyncWrite + Unpin + Send + 'static>(
    mut writer: W,
    mut write_rx: mpsc::UnboundedReceiver<Value>,
    shared: Arc<Shared>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(msg) = write_rx.recv().await {
            if let Err(error) = message::write_message(&mut writer, &msg).await {
                shared.mark_dead(error.to_string());
                break;
            }
        }
    })
}

/// Spawns the reader task that consumes messages until EOF or protocol failure.
pub(crate) fn spawn_reader<R: AsyncRead + Unpin + Send + 'static>(reader: R, shared: Arc<Shared>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut buf = BufReader::new(reader);
        loop {
            match message::read_message(&mut buf).await {
                Ok(msg) => handle_incoming(&shared, msg),
                Err(error) => {
                    shared.mark_dead(error.to_string());
                    break;
                }
            }
        }
    })
}

fn handle_incoming(shared: &Shared, msg: Value) {
    if let Some(method) = msg.get("method").and_then(Value::as_str) {
        if let Some(id) = msg.get("id")
            && !id.is_null()
        {
            shared.lock().findings.touch_activity();
            let reply = reply_to_request(
                id.clone(),
                method,
                msg.get("params"),
                &shared.root_uri,
                &shared.folder_name,
                shared.options.as_ref(),
            );
            shared.send(reply);
            shared.notify();
            return;
        }
        handle_notification(shared, method, msg.get("params").unwrap_or(&Value::Null));
        return;
    }
    handle_response(shared, &msg);
}

fn handle_notification(shared: &Shared, method: &str, params: &Value) {
    let mut inner = shared.lock();
    inner.findings.touch_activity();
    match method {
        "textDocument/publishDiagnostics" => {
            let open_version = params
                .get("uri")
                .and_then(Value::as_str)
                .and_then(uri::uri_to_path)
                .and_then(|path| inner.open_docs.get(&path).map(|doc| doc.version));
            inner.findings.record_publish(params, open_version);
        }
        "$/progress" => inner.findings.record_progress(params),
        "experimental/serverStatus" => inner.findings.record_status(params),
        _ => {}
    }
    drop(inner);
    shared.notify();
}

fn handle_response(shared: &Shared, msg: &Value) {
    let Some(id) = msg.get("id").and_then(Value::as_u64) else {
        shared.lock().findings.touch_activity();
        shared.notify();
        return;
    };
    let init_waiter = {
        let mut inner = shared.lock();
        inner.findings.touch_activity();
        if inner.init_waiter.as_ref().is_some_and(|(wid, _)| *wid == id) {
            inner.init_waiter.take().map(|(_, tx)| tx)
        } else {
            if let Some((path, done)) = inner.pending_pulls.remove(&id) {
                match msg.get("result") {
                    Some(result) => inner.findings.record_pull(&path, result),
                    None => inner.findings.forget_pull(&path),
                }
                done.store(true, Ordering::Release);
            }
            None
        }
    };
    if let Some(tx) = init_waiter {
        let outcome = match msg.get("error") {
            Some(error) => Err(error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("initialize failed")
                .to_owned()),
            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
        };
        let _ = tx.send(outcome);
    }
    shared.notify();
}
