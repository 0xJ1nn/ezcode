//! What ezCODE says about itself to a server, and what it hears from one between calls.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rmcp::ClientHandler;
use rmcp::model::{
    ClientCapabilities, ClientConfig, Implementation, ProgressNotificationParam, ProgressToken, ProtocolVersion,
    Tool as RmcpTool,
};
use rmcp::service::{NotificationContext, RoleClient};
use tokio::sync::{mpsc, watch};

use crate::marks::ToolMark;

/// Who waits for news of which call.
pub(crate) type ProgressMap = Arc<Mutex<HashMap<ProgressToken, mpsc::Sender<()>>>>;

/// Hears one server.
#[derive(Clone)]
pub(crate) struct McpHandler {
    pub(crate) progress: ProgressMap,
    pub(crate) list_dirty: Arc<AtomicBool>,
    pub(crate) changed: watch::Sender<u64>,
}

impl ClientHandler for McpHandler {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("ezcode", env!("CARGO_PKG_VERSION")),
        )
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
    }

    async fn on_progress(&self, params: ProgressNotificationParam, _context: NotificationContext<RoleClient>) {
        let sender = self
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&params.progress_token)
            .cloned();
        if let Some(sender) = sender {
            let _ = sender.try_send(());
        }
    }

    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.list_dirty.store(true, Ordering::Release);
        bump(&self.changed);
    }
}

/// Tells whoever watches the servers that something about one of them is new.
pub(crate) fn bump(changed: &watch::Sender<u64>) {
    changed.send_modify(|value| *value = value.wrapping_add(1));
}

/// Whether the server marks this tool as read-only and non-destructive.
pub(crate) fn is_read_only(tool: &RmcpTool) -> bool {
    tool.annotations
        .as_ref()
        .is_some_and(|notes| notes.read_only_hint == Some(true) && notes.destructive_hint != Some(true))
}

/// What the user agrees to about a tool.
pub(crate) fn tool_mark(tool: &RmcpTool) -> ToolMark {
    ToolMark {
        description: tool.description.as_deref().unwrap_or_default().to_owned(),
        schema: tool.schema_as_json_value(),
        read_only: is_read_only(tool),
    }
}
