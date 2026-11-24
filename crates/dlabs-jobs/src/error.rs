//! Error types for the durable job queue and scheduler.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum JobError {
    #[error("Database error: {0}")]
    Db(#[from] sqlx::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Job not found: {0}")]
    NotFound(i64),

    #[error("Job execution failed: {0}")]
    Execution(String),

    #[error("Cron parse error: {0}")]
    CronParse(String),

    #[error("Schedule parse error: {0}")]
    ScheduleParse(String),

    #[error("Worker error: {0}")]
    Worker(String),
}
