//! Mailbox bridge connecting P2P kernel mailbox delivery to the in-process EventBus.

use dlabs_events::{EventBus, MailboxMessageReceived};
use dlabs_p2p::{MailboxIncoming, P2pHandle};
use tracing::info;

/// Supervised bridge routing P2P mailbox messages to the EventBus.
#[derive(Clone, Debug)]
pub struct MailboxBridge {
    p2p_handle: P2pHandle,
    event_bus: EventBus,
}

impl MailboxBridge {
    /// Creates a new MailboxBridge connecting the P2P handle to the event bus.
    pub fn new(p2p_handle: P2pHandle, event_bus: EventBus) -> Self {
        Self {
            p2p_handle,
            event_bus,
        }
    }

    /// Attaches the router and listener to the P2P handle, drains any existing
    /// messages from the inbox, and dispatches them to the event bus.
    pub async fn start(&self) {
        // 1. In pure Rust 1.0, all mailbox messages are native-core owned
        self.p2p_handle.set_mailbox_router(|_app, _msg_type| true);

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

        // 3. Drain any pending inbox messages
        let pending = self.p2p_handle.drain_rust_mailbox();
        let my_id = self.p2p_handle.endpoint_id().to_string();
        let drained = pending.len();
        for item in pending {
            Self::deliver_to_event_bus(&self.event_bus, &my_id, item).await;
        }

        if drained > 0 {
            info!("MailboxBridge drained and delivered {drained} pending inbox message(s) to event bus");
        }
    }

    async fn deliver_to_event_bus(bus: &EventBus, to: &str, incoming: MailboxIncoming) {
        let payload = serde_json::from_str(&incoming.payload)
            .unwrap_or_else(|_| serde_json::Value::String(incoming.payload));

        let event = MailboxMessageReceived {
            app: incoming.app,
            msg_type: incoming.msg_type,
            from: incoming.sender,
            to: to.to_string(),
            message_id: incoming.id,
            payload,
        };
        bus.publish(event).await;
    }
}
