//! Schema migration runner for DLabsOS core database.

use crate::error::DbError;
use crate::pool::DbPool;
use sqlx::SqlitePool;

/// Embedded authoritative baseline SQL migration for core.sqlite.
pub const BASELINE_SQL: &str = include_str!("../migrations/0001_baseline.sql");

/// Runs all pending core migrations on the provided database pool.
pub async fn migrate(pool: &DbPool) -> Result<(), DbError> {
    migrate_pool(pool.inner()).await
}

/// Runs all pending core migrations on a raw sqlx SqlitePool.
pub async fn migrate_pool(pool: &SqlitePool) -> Result<(), DbError> {
    // 1. Ensure migrations tracking table exists
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS _dlabs_migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name VARCHAR NOT NULL UNIQUE,
            applied_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );",
    )
    .execute(pool)
    .await?;

    // 2. Check if 0001_baseline has been applied
    let applied: bool = sqlx::query(
        "SELECT 1 FROM _dlabs_migrations WHERE name = '0001_baseline' LIMIT 1;",
    )
    .fetch_optional(pool)
    .await?
    .is_some();

    if !applied {
        tracing::info!("Applying core migration: 0001_baseline");

        // Strip single-line comments first, then split statements by ';'
        let clean_sql: String = BASELINE_SQL
            .lines()
            .filter(|line| !line.trim_start().starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n");

        let statements = clean_sql
            .split(';')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());

        let mut tx = pool.begin().await?;
        for stmt in statements {
            sqlx::query(stmt).execute(&mut *tx).await.map_err(|e| {
                DbError::SchemaExecution(format!(
                    "Failed to execute statement in 0001_baseline: {stmt} -> {e}"
                ))
            })?;
        }

        sqlx::query("INSERT INTO _dlabs_migrations (name) VALUES ('0001_baseline');")
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        tracing::info!("Core migration 0001_baseline applied successfully.");
    }

    Ok(())
}

/// Returns true if core migrations have been applied to this pool.
pub async fn is_migrated(pool: &DbPool) -> Result<bool, DbError> {
    let row = sqlx::query(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_dlabs_migrations';",
    )
    .fetch_optional(pool.inner())
    .await?;

    if row.is_none() {
        return Ok(false);
    }

    let applied: bool = sqlx::query(
        "SELECT 1 FROM _dlabs_migrations WHERE name = '0001_baseline' LIMIT 1;",
    )
    .fetch_optional(pool.inner())
    .await?
    .is_some();

    Ok(applied)
}
