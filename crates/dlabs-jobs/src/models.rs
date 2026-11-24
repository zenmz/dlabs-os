//! Data structures for durable jobs.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Pending,
    Reserved,
    Completed,
    Failed,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Reserved => "reserved",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

/// A persisted job record in SQLite `core_jobs`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: i64,
    pub queue: String,
    pub job_type: String,
    pub payload: String,
    pub attempts: u32,
    pub max_attempts: u32,
    pub reserved_at: Option<i64>,
    pub available_at: i64,
    pub created_at: i64,
    pub status: String,
    pub unique_key: Option<String>,
    pub last_error: Option<String>,
}

/// Options when enqueuing a new job.
#[derive(Debug, Clone, Default)]
pub struct EnqueueOptions {
    pub queue: Option<String>,
    pub max_attempts: Option<u32>,
    pub delay_seconds: Option<u64>,
    pub unique_key: Option<String>,
}

/// Aggregated job statistics for monitoring and debugging.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobStats {
    pub total: usize,
    pub pending: usize,
    pub reserved: usize,
    pub completed: usize,
    pub failed: usize,
}
