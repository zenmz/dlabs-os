use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentMeshError {
    #[error("Invalid project ref: {0}")]
    InvalidProjectRef(String),

    #[error("Invalid capability: {0}")]
    InvalidCapability(String),

    #[error("Invalid endpoint id: {0}")]
    InvalidEndpoint(String),

    #[error("Refusal: {0}")]
    Refused(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}
