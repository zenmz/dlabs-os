//! Error types for configuration handling.

use std::path::PathBuf;

/// Errors that can occur during configuration loading or resolution.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// I/O error when reading configuration file.
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    /// Failed to parse TOML configuration.
    #[error("Failed to parse TOML configuration from {path}: {source}")]
    TomlParse {
        path: PathBuf,
        source: toml::de::Error,
    },

    /// Failed to parse port number from environment variable.
    #[error("Invalid port value in environment variable {var}: {value}")]
    InvalidPort { var: String, value: String },

    /// Failed to serialize configuration to TOML.
    #[error("Failed to serialize configuration: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    /// Unknown profile string.
    #[error("Unknown profile: {0}. Expected 'dev' or 'production'")]
    UnknownProfile(String),

    /// Cannot determine system data directory.
    #[error("Unable to determine default system data directory")]
    NoSystemDataDir,
}
