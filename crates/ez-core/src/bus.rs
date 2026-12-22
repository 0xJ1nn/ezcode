//! The event bus: every session state change, to every reader, with none left out.

use std::sync::{Arc, Mutex, PoisonError};

use ez_protocol::Event;
use tokio::sync::mpsc;

/// Publishes `ez-protocol` events to all attached surfaces.
///
/// Each reader has its own queue. A shared ring would drop events for a reader that falls behind,
/// and a transcript with a hole in it cannot be repaired.
#[derive(Clone, Default)]
pub struct EventBus {
    readers: Arc<Mutex<Vec<mpsc::UnboundedSender<Event>>>>,
}

impl EventBus {
    /// Sends one event to every reader still listening.
    pub fn publish(&self, event: &Event) {
        self.readers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|reader| reader.send(event.clone()).is_ok());
    }

    /// Adds a reader, which receives every event published from now on.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<Event> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.readers.lock().unwrap_or_else(PoisonError::into_inner).push(sender);
        receiver
    }
}
