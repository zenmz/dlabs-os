//! Schema migration runner for DLabsOS core database.

use crate::error::DbError;
use crate::pool::DbPool;
use sqlx::SqlitePool;

/// Embedded authoritative baseline SQL migration for core.sqlite.
pub const BASELINE_SQL: &str = include_str!("../migrations/0001_baseline.sql");

/// Ordered core migrations: (name, SQL).
pub const CORE_MIGRATIONS: &[(&str, &str)] = &[
    ("0001_baseline", BASELINE_SQL),
    (
        "0002_workspace_tables",
        include_str!("../migrations/0002_workspace_tables.sql"),
    ),
    (
        "0003_sdk_notifications",
        include_str!("../migrations/0003_sdk_notifications.sql"),
    ),
];

/// Runs all pending core migrations on the provided database pool.
pub async fn migrate(pool: &DbPool) -> Result<(), DbError> {
    migrate_pool(pool.inner()).await
}

/// Runs all pending core migrations on a raw sqlx SqlitePool.
pub async fn migrate_pool(pool: &SqlitePool) -> Result<(), DbError> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS _dlabs_migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name VARCHAR NOT NULL UNIQUE,
            applied_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );",
    )
    .execute(pool)
    .await?;

    for (name, sql) in CORE_MIGRATIONS {
        let applied = sqlx::query("SELECT 1 FROM _dlabs_migrations WHERE name = ? LIMIT 1;")
            .bind(name)
            .fetch_optional(pool)
            .await?
            .is_some();
        if applied {
            continue;
        }

        tracing::info!("Applying core migration: {name}");
        let clean_sql: String = sql
            .lines()
            .filter(|line| !line.trim_start().starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n");

        let mut tx = pool.begin().await?;
        for stmt in clean_sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            sqlx::query(stmt).execute(&mut *tx).await.map_err(|e| {
                DbError::SchemaExecution(format!(
                    "Failed to execute statement in {name}: {stmt} -> {e}"
                ))
            })?;
        }
        sqlx::query("INSERT INTO _dlabs_migrations (name) VALUES (?);")
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }

    Ok(())
}

/// Returns true if every core migration has been applied to this pool.
pub async fn is_migrated(pool: &DbPool) -> Result<bool, DbError> {
    let row = sqlx::query(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_dlabs_migrations';",
    )
    .fetch_optional(pool.inner())
    .await?;

    if row.is_none() {
        return Ok(false);
    }

    let applied: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _dlabs_migrations;")
        .fetch_one(pool.inner())
        .await?;

    Ok(usize::try_from(applied).unwrap_or(0) >= CORE_MIGRATIONS.len())
}
