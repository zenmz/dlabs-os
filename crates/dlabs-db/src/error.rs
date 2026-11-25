use std::path::PathBuf;
use thiserror::Error;

/// Database layer errors.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLx database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Schema execution error: {0}")]
    SchemaExecution(String),

    #[error("Database file not found: {0}")]
    FileNotFound(PathBuf),

    #[error("General database error: {0}")]
    General(String),
}
