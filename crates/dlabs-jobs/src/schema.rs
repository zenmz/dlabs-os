//! SQLite table schema and migration for `core_jobs`.

use crate::error::JobError;
use dlabs_db::DbPool;

/// Initializes the `core_jobs` table and indices if they do not exist.
pub async fn init_jobs_table(pool: &DbPool) -> Result<(), JobError> {
    pool.execute_script(
        "CREATE TABLE IF NOT EXISTS core_jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            queue TEXT NOT NULL DEFAULT 'default',
            job_type TEXT NOT NULL,
            payload TEXT NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0,
            max_attempts INTEGER NOT NULL DEFAULT 3,
            reserved_at INTEGER NULL,
            available_at INTEGER NOT NULL,
            created_at INTEGER NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            unique_key TEXT UNIQUE NULL,
            last_error TEXT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_core_jobs_claim ON core_jobs (queue, status, available_at, reserved_at);
        CREATE INDEX IF NOT EXISTS idx_core_jobs_unique ON core_jobs (unique_key);",
    )
    .await
    .map_err(|e| JobError::Execution(e.to_string()))?;

    Ok(())
}
