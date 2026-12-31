//! Wrapping an MCP tool as `ez_tools::OutsideTool` through `ez_core::run_guest`.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{Answer, Errand, Outcome, run_guest};
use ez_protocol::{Image, ToolResult};
use ez_tools::OutsideTool;
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CancelledNotificationParam, ClientRequest, ProgressToken, RequestId,
    ServerResult, Tool as RmcpTool,
};
use rmcp::service::PeerRequestOptions;
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use crate::call_result::{pictures, words};
use crate::connection::{ConnectionSnapshot, LiveSession};
use crate::handler::ProgressMap;
use crate::servers::ServerStatus;

/// How long a server gets to hear that a call is over.
const LAST_WORD: std::time::Duration = std::time::Duration::from_millis(500);

/// One tool exposed by a connected MCP server.
pub struct McpTool {
    server: String,
    name: String,
    description: String,
    input_schema: Value,
    parallel_safe: bool,
    now: watch::Receiver<ConnectionSnapshot>,
}

impl McpTool {
    pub(crate) fn new(server: String, tool: RmcpTool, now: watch::Receiver<ConnectionSnapshot>) -> Self {
        let parallel_safe = crate::handler::is_read_only(&tool);
        Self {
            server,
            description: clean_description(tool.description.as_deref().unwrap_or_default()),
            input_schema: tool.schema_as_json_value(),
            name: tool.name.into_owned(),
            parallel_safe,
            now,
        }
    }

    /// The connection the server has at this moment, which is another one once it was started again.
    fn live(&self) -> Result<Arc<LiveSession>, String> {
        let now = self.now.borrow();
        let server = &self.server;
        match (&now.status, &now.live) {
            (ServerStatus::Ready { .. }, Some(live)) if now.tools.iter().any(|tool| tool.name == self.name) => {
                Ok(Arc::clone(live))
            }
            (ServerStatus::Ready { .. }, _) => Err(format!("MCP server `{server}` no longer has `{}`", self.name)),
            (ServerStatus::Starting, _) => Err(format!(
                "MCP server `{server}` is starting again; try once more in a moment"
            )),
            (ServerStatus::Retrying { why }, _) => Err(format!(
                "MCP server `{server}` ended and is starting again; try once more in a moment: {why}"
            )),
            (ServerStatus::Stopped { why }, _) => Err(format!("MCP server `{server}` stopped: {why}")),
            (ServerStatus::WaitingForYes | ServerStatus::Changed, _) => Err(format!(
                "MCP server `{server}` waits for the user: ez mcp allow {server}"
            )),
            (ServerStatus::NeedsSignIn, _) => {
                Err(format!("MCP server `{server}` needs a sign-in: ez mcp login {server}"))
            }
            (ServerStatus::Disabled, _) => Err(format!("MCP server `{server}` is switched off")),
        }
    }
}

impl OutsideTool for McpTool {
    fn server(&self) -> &str {
        &self.server
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn input_schema(&self) -> Value {
        self.input_schema.clone()
    }

    fn parallel_safe(&self) -> bool {
        self.parallel_safe
    }

    fn run(&self, input: Value, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = ToolResult> + Send + '_>> {
        Box::pin(self.call(input, cancel))
    }
}

impl McpTool {
    async fn call(&self, input: Value, cancel: CancellationToken) -> ToolResult {
        let live = match self.live() {
            Ok(live) => live,
            Err(message) => return ToolResult::Error { message },
        };
        if let Err(reason) = live.refresh_if_dirty().await {
            return ToolResult::Error {
                message: format!("MCP server `{}` failed to refresh tools: {reason}", self.server),
            };
        }
        if let Some(message) = live.blocked_reason(&self.name) {
            return ToolResult::Error { message };
        }
        let arguments = match input {
            Value::Object(map) => Some(map),
            Value::Null => None,
            _ => {
                return ToolResult::Error {
                    message: format!("tool `{}` expects a JSON object as input", self.name),
                };
            }
        };
        let mut params = CallToolRequestParams::new(self.name.clone());
        if let Some(arguments) = arguments {
            params = params.with_arguments(arguments);
        }
        let errand = Errand {
            silence: live.limits.silence,
            size: live.limits.size,
            overflow: live.overflow_dir.clone(),
        };
        let state = CallState {
            is_error: Arc::new(AtomicBool::new(false)),
            transport_lost: Arc::new(AtomicBool::new(false)),
            active_id: Arc::new(Mutex::new(None)),
            images: Arc::default(),
        };
        let session = Arc::clone(&live);
        let work_state = state.clone();
        let outcome = run_guest(
            errand,
            move |answer| call_server(session, params, cancel, answer, work_state),
            |bytes| {
                std::str::from_utf8(bytes)
                    .map(str::to_owned)
                    .map_err(|error| error.to_string())
            },
        )
        .await;
        self.finish_outcome(outcome, &state, &live).await
    }

    async fn finish_outcome(&self, outcome: Outcome<String>, state: &CallState, live: &LiveSession) -> ToolResult {
        let is_error = state.is_error.load(Ordering::Acquire);
        match outcome {
            Outcome::Ready(text) => {
                let images = std::mem::take(&mut *state.images.lock().unwrap_or_else(PoisonError::into_inner));
                match (is_error, images.is_empty()) {
                    (true, _) => ToolResult::Error { message: text },
                    (false, true) => ToolResult::Ok {
                        output: Value::String(text),
                    },
                    (false, false) => ToolResult::Pictures { text, images },
                }
            }
            Outcome::Late { after } => {
                let request_id = state.active_id.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(id) = request_id {
                    cancel_at_server(&live.peer, id, "call exceeded silence limit").await;
                }
                ToolResult::Error {
                    message: format!(
                        "MCP server `{}` did not respond or report progress within {} (set `guests.time` to change this limit)",
                        self.server,
                        format_duration(after)
                    ),
                }
            }
            Outcome::TooBig { beginning, kept } => {
                let preview = utf8_prefix(&beginning);
                let message = format!(
                    "{preview}\n\n[answer was larger than the memory limit; full answer saved to {}]",
                    kept.display()
                );
                if is_error {
                    ToolResult::Error { message }
                } else {
                    ToolResult::Ok {
                        output: Value::String(message),
                    }
                }
            }
            Outcome::Broken { reason } => {
                if state.transport_lost.load(Ordering::Acquire) {
                    live.mark_lost();
                }
                ToolResult::Error {
                    message: format!("MCP server `{}` failed: {reason}", self.server),
                }
            }
        }
    }
}

#[derive(Clone)]
struct CallState {
    is_error: Arc<AtomicBool>,
    transport_lost: Arc<AtomicBool>,
    active_id: Arc<Mutex<Option<RequestId>>>,
    images: Arc<Mutex<Vec<Arc<Image>>>>,
}

struct ProgressGuard {
    progress: ProgressMap,
    token: ProgressToken,
}

impl Drop for ProgressGuard {
    fn drop(&mut self) {
        self.progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.token);
    }
}

async fn call_server(
    live: Arc<LiveSession>,
    params: CallToolRequestParams,
    cancel: CancellationToken,
    mut answer: Answer,
    state: CallState,
) -> Result<(), String> {
    let request = ClientRequest::CallToolRequest(CallToolRequest::new(params));
    let sending = live
        .peer
        .send_request_with_option(request, PeerRequestOptions::no_options());
    // A server that reads nothing holds up even the sending.
    let sent = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err("stopped by user".to_owned()),
        sent = sending => sent,
    };
    let handle = match sent {
        Ok(handle) => handle,
        Err(error) => {
            if is_transport_error(&error) {
                state.transport_lost.store(true, Ordering::Release);
            }
            return Err(what_went_wrong(&error));
        }
    };
    let request_id = handle.id.clone();
    let token = handle.progress_token.clone();
    *state.active_id.lock().unwrap_or_else(PoisonError::into_inner) = Some(request_id.clone());
    let (progress_tx, mut progress_rx) = mpsc::channel(1);
    live.progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(token.clone(), progress_tx);
    let _guard = ProgressGuard {
        progress: Arc::clone(&live.progress),
        token,
    };
    let response = wait_for_response(&live.peer, handle, request_id, &cancel, &mut progress_rx, &answer).await;
    *state.active_id.lock().unwrap_or_else(PoisonError::into_inner) = None;
    let server_result = match response {
        Ok(result) => result,
        Err(reason) => {
            if reason.starts_with("transport:") {
                state.transport_lost.store(true, Ordering::Release);
                return Err(reason.trim_start_matches("transport:").to_owned());
            }
            return Err(reason);
        }
    };
    match server_result {
        ServerResult::CallToolResult(result) => {
            live.failures.store(0, Ordering::Release);
            state.is_error.store(result.is_error == Some(true), Ordering::Release);
            *state.images.lock().unwrap_or_else(PoisonError::into_inner) = pictures(&result);
            answer
                .write(words(&result).as_bytes())
                .await
                .map_err(|error| error.to_string())
        }
        ServerResult::EmptyResult(_) => {
            live.failures.store(0, Ordering::Release);
            Ok(())
        }
        _ => Err("unexpected response from server".to_owned()),
    }
}

async fn wait_for_response(
    peer: &rmcp::service::Peer<rmcp::RoleClient>,
    handle: rmcp::service::RequestHandle<rmcp::RoleClient>,
    request_id: RequestId,
    cancel: &CancellationToken,
    progress_rx: &mut mpsc::Receiver<()>,
    answer: &Answer,
) -> Result<ServerResult, String> {
    let mut response_fut = std::pin::pin!(handle.await_response());
    let mut progress_open = true;
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                cancel_at_server(peer, request_id, "stopped by user").await;
                return Err("stopped by user".to_owned());
            }
            tick = progress_rx.recv(), if progress_open => {
                if tick.is_some() {
                    answer.alive();
                } else {
                    progress_open = false;
                }
            }
            response = &mut response_fut => {
                return response.map_err(|error| {
                    if is_transport_error(&error) {
                        format!("transport:{}", what_went_wrong(&error))
                    } else {
                        what_went_wrong(&error)
                    }
                });
            }
        }
    }
}

/// Tells the server that nobody waits any more. A server that reads nothing is not waited for either.
async fn cancel_at_server(peer: &rmcp::service::Peer<rmcp::RoleClient>, id: RequestId, why: &str) {
    let word = CancelledNotificationParam::new(Some(id), Some(why.to_owned()));
    let _ = tokio::time::timeout(LAST_WORD, peer.notify_cancelled(word)).await;
}

/// Formats a duration in seconds for error messages.
pub(crate) fn format_duration(duration: std::time::Duration) -> String {
    if duration.subsec_nanos() == 0 {
        format!("{}s", duration.as_secs())
    } else {
        format!("{:.1}s", duration.as_secs_f64())
    }
}

/// What went wrong with a call. Some servers let anybody look at their tools and ask who it is at the first call.
fn what_went_wrong(error: &rmcp::ServiceError) -> String {
    if error.is_authorization_required() {
        "it needs the user to sign in; `ez mcp login` with the name of the server does that".to_owned()
    } else {
        error.to_string()
    }
}

/// Returns whether a service error means the underlying transport dropped.
pub(crate) fn is_transport_error(error: &rmcp::ServiceError) -> bool {
    matches!(
        error,
        rmcp::ServiceError::TransportClosed | rmcp::ServiceError::TransportSend(_)
    )
}

/// Removes hidden characters (Unicode tags, bidi controls, zero width and other controls except newline and tab).
pub(crate) fn clean_description(text: &str) -> String {
    if !text.contains(ez_core::is_hidden) {
        return text.to_owned();
    }
    text.chars().filter(|ch| !ez_core::is_hidden(*ch)).collect()
}

fn utf8_prefix(bytes: &[u8]) -> &str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{clean_description, utf8_prefix};

    #[test]
    fn strips_hidden_characters_and_keeps_valid_utf8_prefix() {
        let dirty = "a\u{200b}b\u{202e}c\u{e0041}\td\ne";
        assert_eq!(clean_description(dirty), "abc\td\ne");
        let bytes = "héllo".as_bytes();
        assert_eq!(utf8_prefix(&bytes[..2]), "h");
    }
}
