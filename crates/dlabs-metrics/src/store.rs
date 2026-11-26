//! SQLite persistence: per-window samples (avg + peak), threshold events, retention and history import.

use crate::types::{round2, Event, NetUsage, Sample, Usage};
use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, info};

/// `PRAGMA user_version`; v1 is the original samples table without a version stamp.
const SCHEMA_VERSION: i64 = 2;

const V2_COLUMNS: &[&str] = &[
    "cpu_max REAL",
    "ram_max REAL",
    "swap_used INTEGER",
    "swap_total INTEGER",
    "swap_pct REAL",
    "net_rx_bps REAL",
    "net_tx_bps REAL",
    "net_rx_max REAL",
    "net_tx_max REAL",
];

const SAMPLE_COLUMNS: &str = "ts, cpu_pct, cpu_max, ram_used, ram_total, ram_pct, ram_max, \
     swap_used, swap_total, swap_pct, disk_used, disk_total, disk_pct, \
     net_rx_bps, net_tx_bps, net_rx_max, net_tx_max";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// SQLite-backed store (WAL), the single metrics writer.
#[derive(Debug, Clone)]
pub struct MetricsStore {
    pool: SqlitePool,
    db_path: PathBuf,
    retention: Duration,
}

fn unix_now() -> i64 {
    Utc::now().timestamp()
}

fn secs(d: Duration) -> i64 {
    i64::try_from(d.as_secs()).unwrap_or(i64::MAX)
}

impl MetricsStore {
    /// Opens or creates the database and migrates it to the current schema in place.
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
            .max_connections(1)
            .connect_with(opts)
            .await?;

        let store = Self {
            pool,
            db_path: path.to_path_buf(),
            retention,
        };
        store.migrate().await?;
        Ok(store)
    }

    async fn migrate(&self) -> Result<(), StoreError> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS samples (
                ts         INTEGER PRIMARY KEY,
                cpu_pct    REAL,
                ram_used   INTEGER,
                ram_total  INTEGER,
                ram_pct    REAL,
                disk_used  INTEGER,
                disk_total INTEGER,
                disk_pct   REAL
            )",
        )
        .execute(&self.pool)
        .await?;

        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&self.pool)
            .await?;
        if version >= SCHEMA_VERSION {
            return self.close_dangling_events().await;
        }

        // a column may already exist on a database touched by an interrupted or pre-release build
        let existing: HashSet<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('samples')")
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .collect();

        let mut tx = self.pool.begin().await?;
        for col in V2_COLUMNS {
            let name = col.split_whitespace().next().unwrap_or_default();
            if !existing.contains(name) {
                sqlx::query(&format!("ALTER TABLE samples ADD COLUMN {col}"))
                    .execute(&mut *tx)
                    .await?;
            }
        }
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS events (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                metric     TEXT NOT NULL,
                threshold  REAL NOT NULL,
                peak       REAL NOT NULL,
                started_at INTEGER NOT NULL,
                ended_at   INTEGER
            )",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS events_started_at ON events(started_at)")
            .execute(&mut *tx)
            .await?;
        sqlx::query(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Ends events left open by a previous run at that run's last persisted sample.
    async fn close_dangling_events(&self) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE events SET ended_at = MAX(started_at, COALESCE((SELECT MAX(ts) FROM samples), started_at))
             WHERE ended_at IS NULL",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Inserts or replaces one persisted window row.
    pub async fn insert(&self, s: &Sample) -> Result<(), StoreError> {
        sqlx::query(&format!(
            "INSERT OR REPLACE INTO samples ({SAMPLE_COLUMNS})
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))
        .bind(s.ts)
        .bind(s.cpu_pct)
        .bind(s.cpu_max)
        .bind(s.ram.used as i64)
        .bind(s.ram.total as i64)
        .bind(s.ram.pct)
        .bind(s.ram_max)
        .bind(s.swap.used as i64)
        .bind(s.swap.total as i64)
        .bind(s.swap.pct)
        .bind(s.disk.used as i64)
        .bind(s.disk.total as i64)
        .bind(s.disk.pct)
        .bind(s.net.rx_bps)
        .bind(s.net.tx_bps)
        .bind(s.net.rx_max)
        .bind(s.net.tx_max)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Samples of the last `range` downsampled into `step` buckets: AVG for levels, MAX for peaks.
    /// v1 rows lack the newer columns, so AVG/MAX skip their NULLs and peaks fall back to the average.
    pub async fn query(&self, range: Duration, step: Duration) -> Result<Vec<Sample>, StoreError> {
        let from = unix_now() - secs(range);
        let step_sec = secs(step).max(1);

        let rows = sqlx::query(
            "SELECT
                (ts / ?1) * ?1 AS bucket,
                AVG(cpu_pct), MAX(COALESCE(cpu_max, cpu_pct)),
                AVG(ram_used), AVG(ram_total), AVG(ram_pct), MAX(COALESCE(ram_max, ram_pct)),
                COALESCE(AVG(swap_used), 0.0), COALESCE(AVG(swap_total), 0.0), COALESCE(AVG(swap_pct), 0.0),
                AVG(disk_used), AVG(disk_total), AVG(disk_pct),
                COALESCE(AVG(net_rx_bps), 0.0), COALESCE(AVG(net_tx_bps), 0.0),
                COALESCE(MAX(COALESCE(net_rx_max, net_rx_bps)), 0.0),
                COALESCE(MAX(COALESCE(net_tx_max, net_tx_bps)), 0.0),
                COUNT(net_rx_bps) = 0
             FROM samples
             WHERE ts >= ?2
             GROUP BY bucket
             ORDER BY bucket",
        )
        .bind(step_sec)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;

        rows.iter()
            .map(|row| {
                let f = |i: usize| -> Result<f64, sqlx::Error> {
                    Ok(row.try_get::<Option<f64>, _>(i)?.unwrap_or(0.0))
                };
                Ok(Sample {
                    ts: row.try_get(0)?,
                    cpu_pct: round2(f(1)?),
                    cpu_max: round2(f(2)?),
                    ram: Usage {
                        used: f(3)? as u64,
                        total: f(4)? as u64,
                        pct: round2(f(5)?),
                    },
                    ram_max: round2(f(6)?),
                    swap: Usage {
                        used: f(7)? as u64,
                        total: f(8)? as u64,
                        pct: round2(f(9)?),
                    },
                    disk: Usage {
                        used: f(10)? as u64,
                        total: f(11)? as u64,
                        pct: round2(f(12)?),
                    },
                    net: NetUsage {
                        rx_bps: round2(f(13)?),
                        tx_bps: round2(f(14)?),
                        rx_max: f(15)?,
                        tx_max: f(16)?,
                        ..Default::default()
                    },
                    legacy: row.try_get::<i64, _>(17)? != 0,
                    ..Default::default()
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }

    /// Inserts a newly opened event and returns its id.
    pub async fn open_event(&self, ev: &Event) -> Result<i64, StoreError> {
        let res = sqlx::query(
            "INSERT INTO events (metric, threshold, peak, started_at, ended_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&ev.metric)
        .bind(ev.threshold)
        .bind(ev.peak)
        .bind(ev.started_at)
        .bind(ev.ended_at)
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid())
    }

    /// Updates peak and end of a stored event; events that failed to insert (id 0) are skipped.
    pub async fn update_event(&self, ev: &Event) -> Result<(), StoreError> {
        if ev.id == 0 {
            return Ok(());
        }
        sqlx::query("UPDATE events SET peak = ?, ended_at = ? WHERE id = ?")
            .bind(ev.peak)
            .bind(ev.ended_at)
            .bind(ev.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Events overlapping the last `range` (ongoing ones included), newest first.
    pub async fn query_events(&self, range: Duration, limit: i64) -> Result<Vec<Event>, StoreError> {
        let from = unix_now() - secs(range);
        let rows = sqlx::query(
            "SELECT id, metric, threshold, peak, started_at, ended_at
             FROM events
             WHERE ended_at IS NULL OR ended_at >= ?
             ORDER BY started_at DESC
             LIMIT ?",
        )
        .bind(from)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.iter()
            .map(|row| {
                Ok(Event {
                    id: row.try_get(0)?,
                    metric: row.try_get(1)?,
                    threshold: row.try_get(2)?,
                    peak: row.try_get(3)?,
                    started_at: row.try_get(4)?,
                    ended_at: row.try_get(5)?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StoreError::from)
    }

    /// Deletes samples and finished events older than the retention window.
    pub async fn cleanup_retention(&self) -> Result<u64, StoreError> {
        let cutoff = unix_now() - secs(self.retention);
        let samples = sqlx::query("DELETE FROM samples WHERE ts < ?")
            .bind(cutoff)
            .execute(&self.pool)
            .await?
            .rows_affected();
        let events = sqlx::query("DELETE FROM events WHERE ended_at IS NOT NULL AND ended_at < ?")
            .bind(cutoff)
            .execute(&self.pool)
            .await?
            .rows_affected();
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await;
        if samples + events > 0 {
            debug!(samples, events, "purged expired metrics rows");
        }
        Ok(samples + events)
    }

    /// Imports samples and events from another metrics database (v1 or v2); returns the source sample count.
    pub async fn import_from(&self, old_db_path: &Path) -> Result<usize, StoreError> {
        if !old_db_path.exists() {
            return Ok(0);
        }
        let is_same = match (old_db_path.canonicalize(), self.db_path.canonicalize()) {
            (Ok(p1), Ok(p2)) => p1 == p2,
            _ => false,
        };
        if is_same {
            return Ok(0);
        }

        let mut conn = self.pool.acquire().await?;
        sqlx::query("ATTACH DATABASE ? AS old")
            .bind(old_db_path.to_string_lossy().into_owned())
            .execute(&mut *conn)
            .await?;
        let result = Self::copy_attached(&mut conn).await;
        sqlx::query("DETACH DATABASE old").execute(&mut *conn).await?;
        let total = result?;
        if total > 0 {
            info!(imported = total, old_path = %old_db_path.display(), "imported metrics history");
        }
        Ok(total)
    }

    async fn copy_attached(conn: &mut sqlx::SqliteConnection) -> Result<usize, StoreError> {
        let has_samples: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM old.sqlite_master WHERE type = 'table' AND name = 'samples'",
        )
        .fetch_one(&mut *conn)
        .await?;
        if has_samples == 0 {
            return Ok(0);
        }
        let old_cols: HashSet<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('samples', 'old')")
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        let select = SAMPLE_COLUMNS
            .split(',')
            .map(str::trim)
            .map(|c| if old_cols.contains(c) { c.to_string() } else { format!("NULL AS {c}") })
            .collect::<Vec<_>>()
            .join(", ");

        let mut tx = sqlx::Connection::begin(&mut *conn).await?;
        sqlx::query(&format!(
            "INSERT OR IGNORE INTO samples ({SAMPLE_COLUMNS}) SELECT {select} FROM old.samples"
        ))
        .execute(&mut *tx)
        .await?;
        let has_events: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM old.sqlite_master WHERE type = 'table' AND name = 'events'",
        )
        .fetch_one(&mut *tx)
        .await?;
        if has_events > 0 {
            sqlx::query(
                "INSERT INTO events (metric, threshold, peak, started_at, ended_at)
                 SELECT o.metric, o.threshold, o.peak, o.started_at, o.ended_at FROM old.events o
                 WHERE NOT EXISTS (
                     SELECT 1 FROM main.events e WHERE e.metric = o.metric AND e.started_at = o.started_at
                 )",
            )
            .execute(&mut *tx)
            .await?;
        }
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM old.samples")
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(usize::try_from(total).unwrap_or(0))
    }

    /// Closes the pool; the database can be reopened afterwards.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// Returns the database file path.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use sqlx::Connection;

    async fn raw_exec(path: &Path, statements: &[&str]) {
        let opts = SqliteConnectOptions::new().filename(path).create_if_missing(true);
        let mut conn = sqlx::SqliteConnection::connect_with(&opts).await.unwrap();
        for stmt in statements {
            sqlx::query(stmt).execute(&mut conn).await.unwrap();
        }
        conn.close().await.unwrap();
    }

    const V1_TABLE: &str = "CREATE TABLE samples (ts INTEGER PRIMARY KEY, cpu_pct REAL, ram_used INTEGER, \
        ram_total INTEGER, ram_pct REAL, disk_used INTEGER, disk_total INTEGER, disk_pct REAL";

    #[tokio::test]
    async fn store_migrates_v1_database_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("metrics.sqlite");
        let now = unix_now();
        let insert_v1 = format!("INSERT INTO samples VALUES ({}, 40, 1, 2, 50, 3, 4, 75)", now - 10);
        raw_exec(&path, &[&format!("{V1_TABLE})"), &insert_v1]).await;

        let st = MetricsStore::open(&path, Duration::from_secs(3600)).await.unwrap();
        let v2 = Sample {
            ts: now - 5,
            cpu_pct: 60.0,
            cpu_max: 90.0,
            swap: Usage {
                pct: 10.0,
                ..Default::default()
            },
            net: NetUsage {
                rx_bps: 100.0,
                rx_max: 400.0,
                ..Default::default()
            },
            ..Default::default()
        };
        st.insert(&v2).await.unwrap();

        let rows = st
            .query(Duration::from_secs(60), Duration::from_secs(3600))
            .await
            .unwrap();
        let r = rows.last().expect("rows");
        assert_eq!((r.cpu_max, r.swap.pct, r.net.rx_max), (90.0, 10.0, 400.0), "v1 NULLs must not drag v2 values");

        let fine = st
            .query(Duration::from_secs(3600), Duration::from_secs(1))
            .await
            .unwrap();
        assert_eq!(fine.len(), 2);
        assert!(fine[0].legacy && !fine[1].legacy, "only the v1-only bucket is legacy");

        let ev = Event {
            metric: "cpu".into(),
            threshold: 90.0,
            peak: 95.0,
            started_at: now - 8,
            ..Default::default()
        };
        assert!(st.open_event(&ev).await.unwrap() > 0);
        st.close().await;

        let st2 = MetricsStore::open(&path, Duration::from_secs(3600)).await.unwrap();
        let evs = st2.query_events(Duration::from_secs(3600), 10).await.unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].ended_at, Some(now - 5), "restart closes the dangling event at the last sample");
        st2.close().await;
    }

    #[tokio::test]
    async fn store_migration_skips_columns_that_already_exist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("metrics.sqlite");
        raw_exec(&path, &[&format!("{V1_TABLE}, cpu_max REAL)")]).await;

        let st = MetricsStore::open(&path, Duration::from_secs(3600))
            .await
            .expect("partially migrated database must still open");
        st.close().await;
    }

    #[tokio::test]
    async fn events_update_query_and_retention() {
        let dir = tempfile::tempdir().unwrap();
        let st = MetricsStore::open(&dir.path().join("m.sqlite"), Duration::from_secs(3600))
            .await
            .unwrap();
        let now = unix_now();

        let mut ongoing = Event {
            metric: "ram".into(),
            threshold: 90.0,
            peak: 91.0,
            started_at: now - 100,
            ..Default::default()
        };
        ongoing.id = st.open_event(&ongoing).await.unwrap();
        ongoing.peak = 99.0;
        st.update_event(&ongoing).await.unwrap();

        let old = Event {
            metric: "cpu".into(),
            threshold: 90.0,
            peak: 95.0,
            started_at: now - 9000,
            ended_at: Some(now - 8000),
            ..Default::default()
        };
        st.open_event(&old).await.unwrap();

        let recent = st.query_events(Duration::from_secs(3600), 200).await.unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!((recent[0].peak, recent[0].ended_at), (99.0, None));
        assert_eq!(st.query_events(Duration::from_secs(86_400), 200).await.unwrap().len(), 2);

        assert_eq!(st.cleanup_retention().await.unwrap(), 1, "only the finished, expired event goes");
        assert_eq!(st.query_events(Duration::from_secs(86_400), 200).await.unwrap().len(), 1);
    }
}
