//! Error types for dlabs-realtime.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum RealtimeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Authentication error: {0}")]
    Auth(String),

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
}
