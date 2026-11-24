//! Error types for process supervision.

use std::path::PathBuf;

/// Errors produced during child process management.
#[derive(Debug, thiserror::Error)]
pub enum SupervisorError {
    /// I/O error during process spawning or communication.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Health probe failure.
    #[error("Health check failed: {0}")]
    HealthCheckFailed(String),

    /// Process is in a crash loop and will not be restarted.
    #[error("Process '{name}' entered crash loop ({restarts} restarts in {window_secs}s)")]
    CrashLoop {
        name: String,
        restarts: usize,
        window_secs: u64,
    },

    /// Stop deadline expired; process had to be forcefully killed.
    #[error("Process '{name}' timed out after {timeout_secs}s and was killed")]
    StopTimeout { name: String, timeout_secs: u64 },

    /// Child process died unexpectedly.
    #[error("Child process exited with status {0}")]
    ProcessExited(i32),

    /// Failed to create or rotate log files.
    #[error("Log error for path {path}: {source}")]
    Log {
        path: PathBuf,
        source: std::io::Error,
    },

    /// General supervisor error.
    #[error("Supervisor error: {0}")]
    General(String),
}
