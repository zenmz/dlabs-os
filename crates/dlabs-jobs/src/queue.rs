//! Durable job queue backed by SQLite.

use crate::error::JobError;
use crate::models::{EnqueueOptions, JobRecord, JobStats, JobStatus};
use dlabs_db::DbPool;
use sqlx::Row;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Durable SQLite-backed queue manager.
#[derive(Debug, Clone)]
pub struct JobQueue {
    pool: DbPool,
}

impl JobQueue {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    /// Enqueues a job. If `unique_key` is provided and a job with that key is currently
    /// pending or reserved, the job is deduplicated and `Ok(None)` is returned.
    pub async fn enqueue(
        &self,
        job_type: &str,
        payload: &str,
        options: EnqueueOptions,
    ) -> Result<Option<i64>, JobError> {
        let now = now_secs();
        let queue = options.queue.as_deref().unwrap_or("default");
        let max_attempts = options.max_attempts.unwrap_or(3);
        let available_at = now + options.delay_seconds.unwrap_or(0) as i64;

        if let Some(ref key) = options.unique_key {
            // Check if active job with this key already exists
            let existing = sqlx::query(
                "SELECT id FROM core_jobs WHERE unique_key = ? AND status IN ('pending', 'reserved')"
            )
            .bind(key)
            .fetch_optional(self.pool.inner())
            .await?;

            if let Some(row) = existing {
                let id: i64 = row.get("id");
                return Ok(Some(id));
            }
        }

        let res = sqlx::query(
            "INSERT INTO core_jobs (queue, job_type, payload, attempts, max_attempts, reserved_at, available_at, created_at, status, unique_key, last_error)
             VALUES (?, ?, ?, 0, ?, NULL, ?, ?, 'pending', ?, NULL)
             ON CONFLICT(unique_key) DO UPDATE SET
                queue = excluded.queue,
                job_type = excluded.job_type,
                payload = excluded.payload,
                attempts = 0,
                max_attempts = excluded.max_attempts,
                reserved_at = NULL,
                available_at = excluded.available_at,
                created_at = excluded.created_at,
                status = 'pending',
                last_error = NULL"
        )
        .bind(queue)
        .bind(job_type)
        .bind(payload)
        .bind(max_attempts as i64)
        .bind(available_at)
        .bind(now)
        .bind(&options.unique_key)
        .execute(self.pool.inner())
        .await?;

        Ok(Some(res.last_insert_rowid()))
    }

    /// Claims the next due job from the given queue using visibility timeout semantics.
    pub async fn claim(
        &self,
        queue: &str,
        visibility_timeout_secs: i64,
    ) -> Result<Option<JobRecord>, JobError> {
        let now = now_secs();
        let timeout_thresh = now.saturating_sub(visibility_timeout_secs);

        // Atomic claim within immediate transaction
        let mut tx = self.pool.inner().begin().await?;

        let candidate = sqlx::query(
            "SELECT id, queue, job_type, payload, attempts, max_attempts, reserved_at, available_at, created_at, status, unique_key, last_error
             FROM core_jobs
             WHERE queue = ?
               AND (
                    (status = 'pending' AND available_at <= ?)
                    OR
                    (status = 'reserved' AND reserved_at <= ?)
               )
             ORDER BY available_at ASC, id ASC
             LIMIT 1"
        )
        .bind(queue)
        .bind(now)
        .bind(timeout_thresh)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(row) = candidate else {
            tx.commit().await?;
            return Ok(None);
        };

        let id: i64 = row.get("id");
        let attempts: i64 = row.get("attempts");
        let new_attempts = attempts + 1;

        sqlx::query(
            "UPDATE core_jobs
             SET status = 'reserved', reserved_at = ?, attempts = ?
             WHERE id = ?"
        )
        .bind(now)
        .bind(new_attempts)
        .bind(id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        let job = JobRecord {
            id,
            queue: row.get("queue"),
            job_type: row.get("job_type"),
            payload: row.get("payload"),
            attempts: new_attempts as u32,
            max_attempts: row.get::<i64, _>("max_attempts") as u32,
            reserved_at: Some(now),
            available_at: row.get("available_at"),
            created_at: row.get("created_at"),
            status: JobStatus::Reserved.as_str().to_string(),
            unique_key: row.get("unique_key"),
            last_error: row.get("last_error"),
        };

        Ok(Some(job))
    }

    /// Marks a job as completed.
    pub async fn complete(&self, id: i64) -> Result<(), JobError> {
        let res = sqlx::query(
            "UPDATE core_jobs
             SET status = 'completed', reserved_at = NULL
             WHERE id = ?"
        )
        .bind(id)
        .execute(self.pool.inner())
        .await?;

        if res.rows_affected() == 0 {
            return Err(JobError::NotFound(id));
        }

        Ok(())
    }

    /// Records job failure, advancing attempts and scheduling retry with exponential backoff
    /// or marking as permanently failed if attempts reached max_attempts.
    pub async fn fail(
        &self,
        id: i64,
        error: &str,
        backoff_base_secs: u64,
    ) -> Result<bool, JobError> {
        let now = now_secs();
        let row = sqlx::query("SELECT attempts, max_attempts FROM core_jobs WHERE id = ?")
            .bind(id)
            .fetch_optional(self.pool.inner())
            .await?;

        let Some(row) = row else {
            return Err(JobError::NotFound(id));
        };

        let attempts: i64 = row.get("attempts");
        let max_attempts: i64 = row.get("max_attempts");

        if attempts >= max_attempts {
            // Permanently failed
            sqlx::query(
                "UPDATE core_jobs
                 SET status = 'failed', reserved_at = NULL, last_error = ?
                 WHERE id = ?"
            )
            .bind(error)
            .bind(id)
            .execute(self.pool.inner())
            .await?;

            Ok(false) // Will not retry
        } else {
            // Schedule retry with exponential backoff: base * 2^(attempts - 1)
            let exponent = (attempts.saturating_sub(1)) as u32;
            let factor = 1u64.checked_shl(exponent).unwrap_or(64);
            let delay = backoff_base_secs.saturating_mul(factor);
            let next_available = now + delay as i64;

            sqlx::query(
                "UPDATE core_jobs
                 SET status = 'pending', reserved_at = NULL, available_at = ?, last_error = ?
                 WHERE id = ?"
            )
            .bind(next_available)
            .bind(error)
            .bind(id)
            .execute(self.pool.inner())
            .await?;

            Ok(true) // Scheduled for retry
        }
    }

    /// Fetches a single job by id.
    pub async fn get_job(&self, id: i64) -> Result<Option<JobRecord>, JobError> {
        let row = sqlx::query(
            "SELECT id, queue, job_type, payload, attempts, max_attempts, reserved_at, available_at, created_at, status, unique_key, last_error
             FROM core_jobs WHERE id = ?"
        )
        .bind(id)
        .fetch_optional(self.pool.inner())
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        Ok(Some(JobRecord {
            id: row.get("id"),
            queue: row.get("queue"),
            job_type: row.get("job_type"),
            payload: row.get("payload"),
            attempts: row.get::<i64, _>("attempts") as u32,
            max_attempts: row.get::<i64, _>("max_attempts") as u32,
            reserved_at: row.get("reserved_at"),
            available_at: row.get("available_at"),
            created_at: row.get("created_at"),
            status: row.get("status"),
            unique_key: row.get("unique_key"),
            last_error: row.get("last_error"),
        }))
    }

    /// Lists jobs ordered by id descending for debugging and administrative view.
    pub async fn list_jobs(&self, limit: u32, offset: u32) -> Result<Vec<JobRecord>, JobError> {
        let rows = sqlx::query(
            "SELECT id, queue, job_type, payload, attempts, max_attempts, reserved_at, available_at, created_at, status, unique_key, last_error
             FROM core_jobs
             ORDER BY id DESC
             LIMIT ? OFFSET ?"
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(self.pool.inner())
        .await?;

        let jobs = rows
            .into_iter()
            .map(|r| JobRecord {
                id: r.get("id"),
                queue: r.get("queue"),
                job_type: r.get("job_type"),
                payload: r.get("payload"),
                attempts: r.get::<i64, _>("attempts") as u32,
                max_attempts: r.get::<i64, _>("max_attempts") as u32,
                reserved_at: r.get("reserved_at"),
                available_at: r.get("available_at"),
                created_at: r.get("created_at"),
                status: r.get("status"),
                unique_key: r.get("unique_key"),
                last_error: r.get("last_error"),
            })
            .collect();

        Ok(jobs)
    }

    /// Computes aggregated queue statistics.
    pub async fn get_stats(&self) -> Result<JobStats, JobError> {
        let rows = sqlx::query(
            "SELECT status, count(*) as count FROM core_jobs GROUP BY status"
        )
        .fetch_all(self.pool.inner())
        .await?;

        let mut stats = JobStats::default();
        for r in rows {
            let status: String = r.get("status");
            let count: i64 = r.get("count");
            let c = count as usize;
            stats.total += c;
            match status.as_str() {
                "pending" => stats.pending += c,
                "reserved" => stats.reserved += c,
                "completed" => stats.completed += c,
                "failed" => stats.failed += c,
                _ => {}
            }
        }

        Ok(stats)
    }
}
