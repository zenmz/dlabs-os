//! Error types for DLabsOS core orchestration and supervised sidecars.

use thiserror::Error;

/// Error conditions originating within the core application layer or supervised sidecars.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Failed to spawn a child sidecar process.
    #[error("Sidecar '{0}' failed to start: {1}")]
    SidecarStart(String, String),

    /// A sidecar's health check did not become healthy within the allotted timeout.
    #[error("Sidecar '{0}' health check timed out: {1}")]
    SidecarHealthTimeout(String, String),

    /// A supervised sidecar exited unexpectedly.
    #[error("Sidecar '{0}' exited unexpectedly with code {1:?}")]
    SidecarExited(String, Option<i32>),

    /// Underlying supervisor error.
    #[error("Supervisor error: {0}")]
    Supervisor(#[from] dlabs_supervisor::SupervisorError),

    /// Configuration resolution error.
    #[error("Configuration error: {0}")]
    Config(#[from] dlabs_config::ConfigError),

    /// P2P node error.
    #[error("P2P error: {0}")]
    P2p(String),

    /// Metrics service error.
    #[error("Metrics error: {0}")]
    Metrics(String),

    /// PTY terminal service error.
    #[error("PTY error: {0}")]
    Pty(String),

    /// Agent runtime service error.
    #[error("Agent error: {0}")]
    Agent(#[from] dlabs_agent::AgentError),

    /// I/O error during sidecar orchestration.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
