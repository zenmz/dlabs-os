use std::path::PathBuf;
use thiserror::Error;

/// Errors produced during contract test execution or coverage analysis.
#[derive(Debug, Error)]
pub enum ContractError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("YAML parse error in {path}: {source}")]
    Yaml {
        path: PathBuf,
        source: serde_yaml::Error,
    },

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Database error: {0}")]
    Database(#[from] dlabs_db::DbError),

    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("HTTP client error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Server error: {0}")]
    Server(String),

    #[error("Match failure in case '{case}': {message}")]
    MatchFailure { case: String, message: String },

    #[error("Assertion failure in case '{case}': {message}")]
    AssertionFailure { case: String, message: String },

    #[error("General error: {0}")]
    General(String),
}
