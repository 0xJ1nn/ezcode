//! Broadcast event bus carrying every session state change as an `ez-protocol` event.

use ez_protocol::Event;
use tokio::sync::broadcast;

/// Default capacity of the in-memory broadcast channel.
const DEFAULT_CAPACITY: usize = 1024;

/// Publishes `ez-protocol` events to all attached surfaces and session loggers.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<Event>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl EventBus {
    /// Creates an event bus with the requested ring-buffer capacity.
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(1));
        Self { sender }
    }

    /// Publishes one event; returns the number of active subscribers that received it.
    pub fn publish(&self, event: Event) -> usize {
        self.sender.send(event).unwrap_or(0)
    }

    /// Subscribes a new consumer to subsequent events.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }
}
