//! Error types for the event bus.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum EventsError {
    #[error("Broadcast channel lagged by {0} messages")]
    Lagged(u64),

    #[error("Broadcast channel closed")]
    Closed,

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
