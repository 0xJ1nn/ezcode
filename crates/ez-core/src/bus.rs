//! The event bus: every session state change, to every reader, in order and with none left out.

use std::sync::{Arc, Mutex, PoisonError};

use ez_protocol::Event;
use tokio::sync::mpsc;

type Reader = Box<dyn FnMut(&Event) -> bool + Send>;

/// Publishes `ez-protocol` events to all attached surfaces.
///
/// A reader is called while the event is published. What a session does next, such as asking a
/// question, therefore always reaches the reader after the events before it. For the same reason a
/// reader must not publish or add readers itself: it would wait for its own end.
#[derive(Clone, Default)]
pub struct EventBus {
    readers: Arc<Mutex<Vec<Reader>>>,
}

impl EventBus {
    /// Passes one event to every reader still listening.
    pub fn publish(&self, event: &Event) {
        self.readers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain_mut(|reader| reader(event));
    }

    /// Adds a reader, which is dropped once it returns false. It must not wait.
    pub fn read_with(&self, reader: impl FnMut(&Event) -> bool + Send + 'static) {
        self.readers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Box::new(reader));
    }

    /// Adds a reader with a queue of its own, which holds every event published from now on.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<Event> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.read_with(move |event| sender.send(event.clone()).is_ok());
        receiver
    }
}
