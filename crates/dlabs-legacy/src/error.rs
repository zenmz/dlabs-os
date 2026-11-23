//! Error types for dlabs-legacy.

use thiserror::Error;

/// Error conditions that can occur in the legacy adapter and strangler proxy.
#[derive(Debug, Error)]
pub enum LegacyError {
    /// Failed to parse ownership table TOML.
    #[error("Failed to parse ownership table: {0}")]
    OwnershipParse(String),

    /// File I/O error reading ownership table.
    #[error("I/O error reading ownership table: {0}")]
    Io(#[from] std::io::Error),

    /// Failed to forward request to legacy upstream.
    #[error("Failed to forward request to legacy backend: {0}")]
    Forward(String),

    /// Invalid upstream target URI.
    #[error("Invalid upstream target URI: {0}")]
    InvalidUri(String),
}
