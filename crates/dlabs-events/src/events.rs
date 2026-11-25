//! Typed domain events for DLabs core and package communication.

use serde::{Deserialize, Serialize};

/// Trait implemented by all publishable typed events.
pub trait Event: Send + Sync + 'static + std::fmt::Debug + Clone {
    fn event_name(&self) -> &'static str;
    fn to_json(&self) -> serde_json::Value;
}

/// Generic untyped event representation for observers and bridges.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawEvent {
    pub name: String,
    pub payload: serde_json::Value,
    pub timestamp_ms: u64,
}

/// Emitted when the desktop window layout is updated.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WindowLayoutUpdated {
    pub payload: serde_json::Value,
}

impl Event for WindowLayoutUpdated {
    fn event_name(&self) -> &'static str {
        "WindowLayoutUpdated"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Emitted when a plugin/package is installed, updated, enabled, or disabled.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginChanged {
    pub plugin_id: String,
    pub action: String,
}

impl Event for PluginChanged {
    fn event_name(&self) -> &'static str {
        "PluginChanged"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Emitted when an identity or TLS certificate is revoked.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CertRevoked {
    pub cert_id: String,
    pub reason: Option<String>,
}

impl Event for CertRevoked {
    fn event_name(&self) -> &'static str {
        "CertRevoked"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Emitted when a new licensing authority event is appended to the local ledger.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthorityEventStored {
    pub event_id: String,
    pub event_type: String,
}

impl Event for AuthorityEventStored {
    fn event_name(&self) -> &'static str {
        "AuthorityEventStored"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Emitted when a P2P mailbox message arrives for an agent or module.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MailboxMessageReceived {
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub msg_type: String,
    pub from: String,
    pub to: String,
    pub message_id: String,
    pub payload: serde_json::Value,
}

impl Event for MailboxMessageReceived {
    fn event_name(&self) -> &'static str {
        "MailboxMessageReceived"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Generic package-defined dynamic event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomEvent {
    pub name: String,
    pub payload: serde_json::Value,
}

impl Event for CustomEvent {
    fn event_name(&self) -> &'static str {
        "CustomEvent"
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}
