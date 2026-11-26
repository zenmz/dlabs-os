//! Error types for dlabs-agent runtime and drivers.

use thiserror::Error;

/// Errors produced during agent session management, turn execution, or driver interactions.
#[derive(Debug, Error)]
pub enum AgentError {
    /// Failure during Claude CLI subprocess execution.
    #[error("CLI process error: {0}")]
    Process(String),

    /// The CLI reported an error for this turn; the turn may still have cost money.
    #[error("{message}")]
    Turn {
        message: String,
        cost_usd: f64,
        budget_exceeded: bool,
    },

    /// Failure communicating with Anthropic Messages API.
    #[error("API driver error: {0}")]
    Api(String),

    /// A tool invocation was denied by permission policy.
    #[error("Tool permission denied: {0}")]
    PermissionDenied(String),

    /// The active turn was cancelled.
    #[error("Turn cancelled")]
    Cancelled,

    /// Requested session was not found in the manager.
    #[error("Session not found: {0}")]
    SessionNotFound(String),

    /// Session mode conflict (isolated vs regular).
    #[error("Session mode conflict for session '{0}'")]
    SessionModeConflict(String),

    /// Missing or invalid authentication credentials.
    #[error("Authentication failed: {0}")]
    Auth(String),

    /// Standard I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization or deserialization error.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// HTTP client transport error.
    #[error("HTTP client error: {0}")]
    Http(#[from] reqwest::Error),

    /// Internal error condition.
    #[error("Internal agent error: {0}")]
    Internal(String),
}
