use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentMeshError {
    /// A caller error (`InvalidArgumentException` upstream).
    #[error("{0}")]
    Invalid(String),

    #[error("database: {0}")]
    Db(#[from] sqlx::Error),

    /// A failure that must leave the inbound frame un-acked so it is replayed.
    #[error("{0}")]
    Retry(String),
}

pub type MeshResult<T> = Result<T, AgentMeshError>;
