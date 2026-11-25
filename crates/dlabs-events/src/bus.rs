//! In-process publish/subscribe event bus.

use crate::events::{Event, RawEvent};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, RwLock};

const DEFAULT_CAPACITY: usize = 1024;

/// In-process asynchronous typed publish/subscribe event bus.
#[derive(Debug, Clone)]
pub struct EventBus {
    capacity: usize,
    senders: Arc<RwLock<HashMap<TypeId, Box<dyn Any + Send + Sync>>>>,
    raw_sender: broadcast::Sender<RawEvent>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl EventBus {
    /// Creates a new EventBus with the specified channel buffer capacity per event type.
    pub fn new(capacity: usize) -> Self {
        let (raw_sender, _) = broadcast::channel(capacity);
        Self {
            capacity,
            senders: Arc::new(RwLock::new(HashMap::new())),
            raw_sender,
        }
    }

    /// Subscribes to typed events of type `E`.
    pub async fn subscribe<E: Event>(&self) -> broadcast::Receiver<E> {
        let mut map = self.senders.write().await;
        let type_id = TypeId::of::<E>();

        if let Some(boxed) = map.get(&type_id)
            && let Some(sender) = boxed.downcast_ref::<broadcast::Sender<E>>()
        {
            return sender.subscribe();
        }

        let (sender, rx) = broadcast::channel::<E>(self.capacity);
        map.insert(type_id, Box::new(sender));
        rx
    }

    /// Publishes a typed event to all active subscribers.
    /// Returns the number of receivers that received the typed event.
    pub async fn publish<E: Event>(&self, event: E) -> usize {
        let raw_payload = event.to_json();
        let raw_event = RawEvent {
            name: event.event_name().to_string(),
            payload: raw_payload,
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        };

        // Notify raw observers/bridges
        let _ = self.raw_sender.send(raw_event);

        let map = self.senders.read().await;
        let type_id = TypeId::of::<E>();

        if let Some(boxed) = map.get(&type_id)
            && let Some(sender) = boxed.downcast_ref::<broadcast::Sender<E>>()
        {
            return sender.send(event).unwrap_or(0);
        }

        0
    }

    /// Subscribes to all raw events emitted on the bus.
    pub fn subscribe_raw(&self) -> broadcast::Receiver<RawEvent> {
        self.raw_sender.subscribe()
    }

    /// Publishes an arbitrary untyped/raw event directly.
    pub fn publish_raw(&self, name: impl Into<String>, payload: serde_json::Value) -> usize {
        let raw_event = RawEvent {
            name: name.into(),
            payload,
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        };
        self.raw_sender.send(raw_event).unwrap_or(0)
    }
}
