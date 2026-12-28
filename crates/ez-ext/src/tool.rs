//! Wrapping an MCP tool as `ez_tools::OutsideTool` through `ez_core::run_guest`.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ez_core::{Answer, Errand, Outcome, run_guest};
use ez_protocol::ToolResult;
use ez_tools::OutsideTool;
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResult, CancelledNotificationParam, ClientRequest, ContentBlock,
    ProgressToken, RequestId, ResourceContents, ServerResult, Tool as RmcpTool,
};
use rmcp::service::PeerRequestOptions;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::connection::LiveSession;
use crate::handler::ProgressMap;

/// How long a server gets to hear that a call is over.
const LAST_WORD: std::time::Duration = std::time::Duration::from_millis(500);

/// One tool exposed by a connected MCP server.
pub struct McpTool {
    server: String,
    name: String,
    description: String,
    input_schema: Value,
    live: Arc<LiveSession>,
}

impl McpTool {
    pub(crate) fn new(server: String, tool: RmcpTool, live: Arc<LiveSession>) -> Self {
        Self {
            server,
            description: clean_description(tool.description.as_deref().unwrap_or_default()),
            input_schema: tool.schema_as_json_value(),
            name: tool.name.into_owned(),
            live,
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

    fn run(&self, input: Value, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = ToolResult> + Send + '_>> {
        Box::pin(self.call(input, cancel))
    }
}

impl McpTool {
    async fn call(&self, input: Value, cancel: CancellationToken) -> ToolResult {
        if let Err(reason) = self.live.refresh_if_dirty().await {
            return ToolResult::Error {
                message: format!("MCP server `{}` failed to refresh tools: {reason}", self.server),
            };
        }
        if let Some(message) = self.live.blocked_reason(&self.name) {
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
            silence: self.live.limits.silence,
            size: self.live.limits.size,
            overflow: self.live.overflow_dir.clone(),
        };
        let state = CallState {
            is_error: Arc::new(AtomicBool::new(false)),
            transport_lost: Arc::new(AtomicBool::new(false)),
            active_id: Arc::new(Mutex::new(None)),
        };
        let live = Arc::clone(&self.live);
        let work_state = state.clone();
        let outcome = run_guest(
            errand,
            move |answer| call_server(live, params, cancel, answer, work_state),
            |bytes| {
                std::str::from_utf8(bytes)
                    .map(str::to_owned)
                    .map_err(|error| error.to_string())
            },
        )
        .await;
        self.finish_outcome(outcome, &state).await
    }

    async fn finish_outcome(&self, outcome: Outcome<String>, state: &CallState) -> ToolResult {
        let is_error = state.is_error.load(Ordering::Acquire);
        match outcome {
            Outcome::Ready(text) => {
                if is_error {
                    ToolResult::Error { message: text }
                } else {
                    ToolResult::Ok {
                        output: Value::String(text),
                    }
                }
            }
            Outcome::Late { after } => {
                let request_id = state.active_id.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(id) = request_id {
                    cancel_at_server(&self.live.peer, id, "call exceeded silence limit").await;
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
                    self.live.mark_lost();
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
            return Err(error.to_string());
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
            let text = format_call_result(&result);
            answer.write(text.as_bytes()).await.map_err(|error| error.to_string())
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
                        format!("transport:{error}")
                    } else {
                        error.to_string()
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

fn format_call_result(result: &CallToolResult) -> String {
    let mut parts = Vec::with_capacity(result.content.len());
    for block in &result.content {
        match block {
            ContentBlock::Text(text) => parts.push(text.text.clone()),
            ContentBlock::Image(image) => parts.push(format!("[image: {}]", image.mime_type)),
            ContentBlock::Audio(audio) => parts.push(format!("[audio: {}]", audio.mime_type)),
            ContentBlock::ResourceLink(link) => {
                if link.name.is_empty() {
                    parts.push(format!("[resource link: {}]", link.uri));
                } else {
                    parts.push(format!("[resource link: {} ({})]", link.name, link.uri));
                }
            }
            ContentBlock::Resource(embedded) => match &embedded.resource {
                ResourceContents::TextResourceContents { text, .. } => parts.push(text.clone()),
                ResourceContents::BlobResourceContents { uri, mime_type, .. } => match mime_type {
                    Some(mime) => parts.push(format!("[resource: {uri} ({mime})]")),
                    None => parts.push(format!("[resource: {uri}]")),
                },
                _ => parts.push("[resource]".to_owned()),
            },
            _ => parts.push("[unsupported content]".to_owned()),
        }
    }
    let joined = parts.join("\n");
    if !joined.is_empty() {
        return joined;
    }
    match &result.structured_content {
        Some(value) => serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
        None => String::new(),
    }
}

fn utf8_prefix(bytes: &[u8]) -> &str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use rmcp::model::{CallToolResult, ContentBlock, Resource};
    use serde_json::json;

    use super::{clean_description, format_call_result, utf8_prefix};

    #[test]
    fn formats_content_blocks_and_structured_fallback() {
        let result = CallToolResult::success(vec![
            ContentBlock::text("first"),
            ContentBlock::image("abc", "image/png"),
            ContentBlock::audio("def", "audio/wav"),
            ContentBlock::resource_link(Resource::new("file:///a.txt", "a.txt")),
            ContentBlock::text("last"),
        ]);
        assert_eq!(
            format_call_result(&result),
            "first\n[image: image/png]\n[audio: audio/wav]\n[resource link: a.txt (file:///a.txt)]\nlast"
        );
        let mut structured = CallToolResult::default();
        structured.structured_content = Some(json!({ "ok": true }));
        assert!(format_call_result(&structured).contains("\"ok\": true"));
    }

    #[test]
    fn strips_hidden_characters_and_keeps_valid_utf8_prefix() {
        let dirty = "a\u{200b}b\u{202e}c\u{e0041}\td\ne";
        assert_eq!(clean_description(dirty), "abc\td\ne");
        let bytes = "héllo".as_bytes();
        assert_eq!(utf8_prefix(&bytes[..2]), "h");
    }
}
