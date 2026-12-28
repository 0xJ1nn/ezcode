//! A host in the window's own process, for when no server can be reached.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use ez_client::{Heard, HostHere, Place, Tell};
use ez_protocol::{Start, UiAction, UiUpdate};
use tokio::sync::mpsc;

use crate::host::{Host, Msg};

/// The window of a host in the same process.
const ONLY: u64 = 0;

/// The file for what closed windows leave.
pub(crate) fn shelf_path() -> Option<PathBuf> {
    Place::folder().map(|dir| dir.join("left.json"))
}

/// A host in this process, with a thread of its own.
struct OwnHost {
    msgs: mpsc::UnboundedSender<Msg>,
    thread: JoinHandle<()>,
}

/// Runs the sessions in this process.
pub fn host_here(start: Start, tell: Arc<Tell>) -> Box<dyn HostHere> {
    let (msgs, inbox) = mpsc::unbounded_channel();
    let (news, mut heard) = mpsc::unbounded_channel::<UiUpdate>();
    let _ = msgs.send(Msg::Join(ONLY, Box::new(start), news));
    std::thread::spawn(move || {
        while let Some(update) = heard.blocking_recv() {
            tell(Heard::Update(Box::new(update)));
        }
    });
    let own = msgs.clone();
    let thread = std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Runtime::new() {
            runtime.block_on(async { Host::new(own, shelf_path()).run(inbox).await });
        }
    });
    Box::new(OwnHost { msgs, thread })
}

impl HostHere for OwnHost {
    fn act(&self, action: UiAction) -> bool {
        self.msgs.send(Msg::Act(ONLY, action)).is_ok()
    }

    fn end(self: Box<Self>) {
        let _ = self.msgs.send(Msg::Leave(ONLY));
        let _ = self.msgs.send(Msg::Stop);
        let _ = self.thread.join();
    }
}
