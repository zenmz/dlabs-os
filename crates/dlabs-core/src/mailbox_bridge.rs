//! Mailbox bridge connecting P2P kernel mailbox delivery to the in-process EventBus.

use dlabs_events::{EventBus, MailboxMessageReceived};
use dlabs_legacy::ownership::{ModuleState, OwnershipMap};
use dlabs_p2p::{MailboxIncoming, P2pHandle};
use std::sync::Arc;
use tracing::info;

/// Supervised bridge routing P2P mailbox messages based on ownership.toml.
#[derive(Clone, Debug)]
pub struct MailboxBridge {
    p2p_handle: P2pHandle,
    event_bus: EventBus,
    ownership_map: Arc<OwnershipMap>,
    force_legacy: Vec<String>,
}

impl MailboxBridge {
    /// Creates a new MailboxBridge connecting the P2P handle to the event bus.
    pub fn new(
        p2p_handle: P2pHandle,
        event_bus: EventBus,
        ownership_map: Arc<OwnershipMap>,
        force_legacy: Vec<String>,
    ) -> Self {
        Self {
            p2p_handle,
            event_bus,
            ownership_map,
            force_legacy,
        }
    }

    /// Attaches the router and listener to the P2P handle, drains any existing Rust-owned
    /// messages from the inbox, and dispatches them to the event bus.
    pub async fn start(&self) {
        let ownership = Arc::clone(&self.ownership_map);
        let force_legacy = self.force_legacy.clone();

        // 1. Install mailbox router on P2pHandle
        self.p2p_handle.set_mailbox_router(move |app, msg_type| {
            ownership.resolve_mailbox(app, msg_type, &force_legacy) == ModuleState::Rust
        });

        // 2. Install mailbox listener on P2pHandle
        let bus = self.event_bus.clone();
        let my_id = self.p2p_handle.endpoint_id().to_string();
        self.p2p_handle.set_mailbox_listener(move |incoming| {
            let bus = bus.clone();
            let to = my_id.clone();
            tokio::spawn(async move {
                Self::deliver_to_event_bus(&bus, &to, incoming).await;
            });
        });

        // 3. Drain any pending Rust-owned inbox messages
        let pending = self.p2p_handle.drain_rust_mailbox();
        let my_id = self.p2p_handle.endpoint_id().to_string();
        let drained = pending.len();
        for item in pending {
            Self::deliver_to_event_bus(&self.event_bus, &my_id, item).await;
        }
        info!(drained, "Mailbox bridge started and pending items drained");
    }

    /// Helper to convert a MailboxIncoming message into MailboxMessageReceived and publish it to the bus.
    pub async fn deliver_to_event_bus(bus: &EventBus, to: &str, item: MailboxIncoming) {
        let payload_json: serde_json::Value = serde_json::from_str(&item.payload)
            .unwrap_or_else(|_| serde_json::Value::String(item.payload));

        let event = MailboxMessageReceived {
            app: item.app,
            msg_type: item.msg_type,
            from: item.sender,
            to: to.to_string(),
            message_id: item.id,
            payload: payload_json,
        };

        bus.publish(event).await;
    }
}
