//! Durable SQLite job queue, retry backoff, worker pool, and cron/interval scheduler.

pub mod error;
pub mod models;
pub mod queue;
pub mod schema;
pub mod scheduler;
pub mod worker;

pub use error::JobError;
pub use models::{EnqueueOptions, JobRecord, JobStats, JobStatus};
pub use queue::JobQueue;
pub use schema::init_jobs_table;
pub use scheduler::{due, Cron, Overlap, Schedule, SchedulerService};
pub use worker::{FnJobHandler, JobHandler, WorkerPool};
