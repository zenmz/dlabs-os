//! SQLite persistence store for metrics samples and history import.

use crate::types::{round2, Sample, Usage};
use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, info};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// SQLite-backed store holding historical metric snapshots.
#[derive(Debug, Clone)]
pub struct MetricsStore {
    pool: SqlitePool,
    db_path: PathBuf,
    retention: Duration,
}

impl MetricsStore {
    /// Opens or creates the SQLite database with WAL mode and initial schema.
    pub async fn open(path: &Path, retention: Duration) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .busy_timeout(Duration::from_millis(5000))
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(opts)
            .await?;

        // Initialize table if not exists (identical to Go metricsd schema)
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS samples (
                ts         INTEGER PRIMARY KEY,
                cpu_pct    REAL,
                ram_used   INTEGER,
                ram_total  INTEGER,
                ram_pct    REAL,
                disk_used  INTEGER,
                disk_total INTEGER,
                disk_pct   REAL
            );
            "#,
        )
        .execute(&pool)
        .await?;

        Ok(Self {
            pool,
            db_path: path.to_path_buf(),
            retention,
        })
    }

    /// Inserts or replaces a single sample into the database.
    pub async fn insert(&self, s: &Sample) -> Result<(), StoreError> {
        sqlx::query(
            r#"
            INSERT OR REPLACE INTO samples
            (ts, cpu_pct, ram_used, ram_total, ram_pct, disk_used, disk_total, disk_pct)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )
        .bind(s.ts)
        .bind(s.cpu_pct)
        .bind(s.ram.used as i64)
        .bind(s.ram.total as i64)
        .bind(s.ram.pct)
        .bind(s.disk.used as i64)
        .bind(s.disk.total as i64)
        .bind(s.disk.pct)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Queries samples from the last `range` duration, downsampled into `step` buckets using AVG.
    pub async fn query(&self, range: Duration, step: Duration) -> Result<Vec<Sample>, StoreError> {
        let now = Utc::now().timestamp();
        let from_ts = now - range.as_secs() as i64;
        let step_sec = (step.as_secs() as i64).max(1);

        let rows = sqlx::query(
            r#"
            SELECT
                (ts / ?1) * ?1 AS bucket,
                AVG(cpu_pct)    AS avg_cpu,
                AVG(ram_used)   AS avg_ram_used,
                AVG(ram_total)  AS avg_ram_total,
                AVG(ram_pct)    AS avg_ram_pct,
                AVG(disk_used)  AS avg_disk_used,
                AVG(disk_total) AS avg_disk_total,
                AVG(disk_pct)   AS avg_disk_pct
            FROM samples
            WHERE ts >= ?2
            GROUP BY bucket
            ORDER BY bucket ASC
            "#,
        )
        .bind(step_sec)
        .bind(from_ts)
        .fetch_all(&self.pool)
        .await?;

        let mut samples = Vec::with_capacity(rows.len());
        for row in rows {
            let bucket: i64 = row.try_get("bucket")?;
            let avg_cpu: Option<f64> = row.try_get("avg_cpu")?;
            let avg_ram_used: Option<f64> = row.try_get("avg_ram_used")?;
            let avg_ram_total: Option<f64> = row.try_get("avg_ram_total")?;
            let avg_ram_pct: Option<f64> = row.try_get("avg_ram_pct")?;
            let avg_disk_used: Option<f64> = row.try_get("avg_disk_used")?;
            let avg_disk_total: Option<f64> = row.try_get("avg_disk_total")?;
            let avg_disk_pct: Option<f64> = row.try_get("avg_disk_pct")?;

            samples.push(Sample {
                ts: bucket,
                cpu_pct: round2(avg_cpu.unwrap_or(0.0)),
                per_cpu_pct: None,
                ram: Usage {
                    used: avg_ram_used.unwrap_or(0.0) as u64,
                    total: avg_ram_total.unwrap_or(0.0) as u64,
                    pct: round2(avg_ram_pct.unwrap_or(0.0)),
                },
                swap: Usage::default(),
                disk: Usage {
                    used: avg_disk_used.unwrap_or(0.0) as u64,
                    total: avg_disk_total.unwrap_or(0.0) as u64,
                    pct: round2(avg_disk_pct.unwrap_or(0.0)),
                },
            });
        }

        Ok(samples)
    }

    /// Deletes samples older than the retention window.
    pub async fn cleanup_retention(&self) -> Result<u64, StoreError> {
        let cutoff = Utc::now().timestamp() - self.retention.as_secs() as i64;
        let res = sqlx::query("DELETE FROM samples WHERE ts < ?1")
            .bind(cutoff)
            .execute(&self.pool)
            .await?;

        let affected = res.rows_affected();
        if affected > 0 {
            let _ = sqlx::query("PRAGMA wal_checkpoint(PASSIVE)")
                .execute(&self.pool)
                .await;
            debug!(deleted = affected, "purged expired metrics samples");
        }
        Ok(affected)
    }

    /// Imports historical samples from an existing metrics database file.
    pub async fn import_from(&self, old_db_path: &Path) -> Result<usize, StoreError> {
        if !old_db_path.exists() {
            return Ok(0);
        }

        // Avoid self-import
        let is_same = match (old_db_path.canonicalize(), self.db_path.canonicalize()) {
            (Ok(p1), Ok(p2)) => p1 == p2,
            _ => false,
        };
        if is_same {
            return Ok(0);
        }

        let opts = SqliteConnectOptions::new()
            .filename(old_db_path)
            .read_only(true);

        let old_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;

        let rows = sqlx::query(
            "SELECT ts, cpu_pct, ram_used, ram_total, ram_pct, disk_used, disk_total, disk_pct FROM samples",
        )
        .fetch_all(&old_pool)
        .await?;

        let total = rows.len();
        if total == 0 {
            return Ok(0);
        }

        let mut tx = self.pool.begin().await?;
        for row in rows {
            let ts: i64 = row.try_get("ts")?;
            let cpu_pct: f64 = row.try_get("cpu_pct")?;
            let ram_used: i64 = row.try_get("ram_used")?;
            let ram_total: i64 = row.try_get("ram_total")?;
            let ram_pct: f64 = row.try_get("ram_pct")?;
            let disk_used: i64 = row.try_get("disk_used")?;
            let disk_total: i64 = row.try_get("disk_total")?;
            let disk_pct: f64 = row.try_get("disk_pct")?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO samples
                (ts, cpu_pct, ram_used, ram_total, ram_pct, disk_used, disk_total, disk_pct)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
            )
            .bind(ts)
            .bind(cpu_pct)
            .bind(ram_used)
            .bind(ram_total)
            .bind(ram_pct)
            .bind(disk_used)
            .bind(disk_total)
            .bind(disk_pct)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        info!(imported = total, old_path = %old_db_path.display(), "imported metrics history");
        Ok(total)
    }

    /// Returns the database file path.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }
}
