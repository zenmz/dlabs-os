use super::status::OrderStatus;
use super::topic::OrderTopic;
use crate::error::CommerceError;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt::Debug;
use std::sync::RwLock;

/// P2P transport trait for sending mailbox messages.
pub trait P2pMailboxTransport: Debug + Send + Sync {
    fn is_known_contact(&self, endpoint_id: &str) -> bool;
    fn mailbox_send(
        &self,
        recipient_endpoint_id: &str,
        app: &str,
        msg_type: &str,
        correlation_id: &str,
        payload: Value,
    ) -> Result<(), CommerceError>;
}

/// Sent message record for mock transport inspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMailboxMessage {
    pub recipient: String,
    pub app: String,
    pub msg_type: String,
    pub correlation_id: String,
    pub payload: Value,
}

/// In-memory mock transport for unit testing
#[derive(Debug, Default)]
pub struct MockMailboxTransport {
    pub known_contacts: RwLock<HashSet<String>>,
    pub sent_messages: RwLock<Vec<SentMailboxMessage>>,
}

impl MockMailboxTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_contact(&self, endpoint_id: &str) {
        if let Ok(mut set) = self.known_contacts.write() {
            set.insert(endpoint_id.to_string());
        }
    }
}

impl P2pMailboxTransport for MockMailboxTransport {
    fn is_known_contact(&self, endpoint_id: &str) -> bool {
        self.known_contacts
            .read()
            .map(|set| set.contains(endpoint_id))
            .unwrap_or(false)
    }

    fn mailbox_send(
        &self,
        recipient_endpoint_id: &str,
        app: &str,
        msg_type: &str,
        correlation_id: &str,
        payload: Value,
    ) -> Result<(), CommerceError> {
        if let Ok(mut list) = self.sent_messages.write() {
            list.push(SentMailboxMessage {
                recipient: recipient_endpoint_id.to_string(),
                app: app.to_string(),
                msg_type: msg_type.to_string(),
                correlation_id: correlation_id.to_string(),
                payload,
            });
        }
        Ok(())
    }
}

/// Single send path for all verticals matching `App\Commerce\Order\OrderMessenger`.
pub struct OrderMessenger<'a> {
    p2p: &'a dyn P2pMailboxTransport,
}

impl<'a> OrderMessenger<'a> {
    pub fn new(p2p: &'a dyn P2pMailboxTransport) -> Self {
        Self { p2p }
    }

    pub fn send(
        &self,
        recipient_endpoint_id: &str,
        msg_type: &str,
        order_id: &str,
        payload: Value,
    ) -> Result<(), CommerceError> {
        self.assert_known_contact(recipient_endpoint_id)?;
        let correlation_id = format!("{}:{}", order_id, msg_type);
        self.p2p.mailbox_send(
            recipient_endpoint_id,
            OrderTopic::APP,
            msg_type,
            &correlation_id,
            payload,
        )
    }

    pub fn send_status_notice(
        &self,
        recipient_endpoint_id: &str,
        order_id: &str,
        status: OrderStatus,
        reason_code: &str,
        now: i64,
    ) -> Result<(), CommerceError> {
        let payload = json!({
            "order_id": order_id,
            "status": status.as_str(),
            "reason_code": reason_code,
            "at": now,
        });
        self.send(recipient_endpoint_id, OrderTopic::MSG_ORDER_STATUS, order_id, payload)
    }

    pub fn assert_known_contact(&self, endpoint_id: &str) -> Result<(), CommerceError> {
        if !self.p2p.is_known_contact(endpoint_id) {
            return Err(CommerceError::UnknownContact(endpoint_id.to_string()));
        }
        Ok(())
    }
}
