//! Database splitter: splits legacy monolithic database.sqlite into core.sqlite and per-package databases.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::error::DbError;
use crate::migration::migrate_pool;
use crate::pool::{DbPool, DbPoolOptions};

/// Report of the database split operation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SplitReport {
    /// Path to created core.sqlite
    pub core_db_path: PathBuf,
    /// Core tables and their row counts
    pub core_tables: HashMap<String, i64>,
    /// Framework tables that were dropped
    pub dropped_framework_tables: Vec<String>,
    /// Package databases created and their table row counts
    pub packages: HashMap<String, HashMap<String, i64>>,
    /// Total rows copied
    pub total_rows_copied: i64,
}

/// Core table names that belong to core.sqlite
pub const CORE_TABLES: &[&str] = &[
    "projects",
    "settings",
    "agent_rosters",
    "agent_audit_log",
    "agent_contact_overrides",
    "agent_private_projects",
    "agent_outbound",
    "agent_peer_cards",
    "agent_inbound",
    "agent_approvals",
    "agent_threads",
    "agent_thread_turns",
    "agent_repo_bindings",
    "agent_task_inbox",
    "agent_task_outbox",
    "agent_local_calls",
    "agent_scoped_tokens",
    "p2p_mailbox_dead_letters",
    "license_issuer_events",
    "license_authority_events",
    "license_checkpoints",
    "license_entitlement_cache",
    "license_trials",
    "license_gate_snapshots",
    "dmarket_orders",
    "sdk_notifications",
];

/// Laravel framework tables to be dropped
pub const FRAMEWORK_TABLES: &[&str] = &[
    "migrations",
    "users",
    "password_reset_tokens",
    "sessions",
    "cache",
    "cache_locks",
    "jobs",
    "job_batches",
    "failed_jobs",
    "sqlite_sequence",
];

/// Identifies the package slug for a given table name.
pub fn table_package_owner(table: &str) -> Option<&'static str> {
    if table.starts_with("dwebenv_") || table == "project_processes" || table == "workspaces" {
        Some("dwebenv")
    } else if table.starts_with("dcode_") {
        Some("dcode")
    } else if table.starts_with("ai_chat_") {
        Some("ai-chat")
    } else if table.starts_with("dnote_") {
        Some("dnote")
    } else if table.starts_with("dcalendar_") {
        Some("dcalendar")
    } else if table.starts_with("dchat_") {
        Some("dchat")
    } else if table.starts_with("dproject_") {
        Some("dproject")
    } else if table.starts_with("dmarket_") || table == "license_bundle_vault" {
        Some("dmarket")
    } else if table.starts_with("dspec_") {
        Some("dspec")
    } else if table.starts_with("dvault_") {
        Some("dvault")
    } else {
        None
    }
}

/// Splits a legacy SQLite database into core.sqlite and per-package databases.
pub async fn split_legacy_database(
    legacy_db_path: &Path,
    output_dir: &Path,
) -> Result<SplitReport, DbError> {
    if !legacy_db_path.is_file() {
        return Err(DbError::FileNotFound(legacy_db_path.to_path_buf()));
    }

    std::fs::create_dir_all(output_dir)?;
    let core_db_path = output_dir.join("core.sqlite");

    // 1. Connect to legacy database to inspect tables
    let legacy_pool = DbPool::connect_legacy(legacy_db_path).await?;
    let tables: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%';",
    )
    .fetch_all(legacy_pool.inner())
    .await?
    .into_iter()
    .filter_map(|r| r.try_get::<String, _>("name").ok())
    .collect();

    let mut report = SplitReport {
        core_db_path: core_db_path.clone(),
        ..Default::default()
    };

    // 2. Initialize core.sqlite and run baseline migrations
    let core_pool = DbPool::connect(&core_db_path).await?;
    migrate_pool(core_pool.inner()).await?;

    // 3. Process each table from legacy database
    for table in &tables {
        if FRAMEWORK_TABLES.contains(&table.as_str()) {
            report.dropped_framework_tables.push(table.clone());
            continue;
        }

        if CORE_TABLES.contains(&table.as_str()) {
            // Copy data to core.sqlite
            let count = copy_table_data(&legacy_pool, &core_pool, table).await?;
            report.core_tables.insert(table.clone(), count);
            report.total_rows_copied += count;
        } else if let Some(package) = table_package_owner(table) {
            // Copy data to package database
            let package_dir = output_dir.join("packages").join(package);
            std::fs::create_dir_all(&package_dir)?;
            let package_db = package_dir.join("db.sqlite");

            let pkg_pool = DbPool::connect_with_options(
                &package_db,
                &DbPoolOptions {
                    create_if_missing: true,
                    ..Default::default()
                },
            )
            .await?;

            ensure_table_with_parents(&legacy_pool, &pkg_pool, table, &mut report, package).await?;
            let count = copy_table_data(&legacy_pool, &pkg_pool, table).await?;

            report
                .packages
                .entry(package.to_string())
                .or_default()
                .insert(table.clone(), count);
            report.total_rows_copied += count;
        }
    }

    tracing::info!(
        "Database split completed: core.sqlite created with {} tables, {} rows copied.",
        report.core_tables.len(),
        report.total_rows_copied
    );

    Ok(report)
}

async fn copy_table_data(
    source_pool: &DbPool,
    target_pool: &DbPool,
    table: &str,
) -> Result<i64, DbError> {
    // Get column names for the table
    let cols: Vec<String> = sqlx::query(&format!("PRAGMA table_info(\"{table}\");"))
        .fetch_all(source_pool.inner())
        .await?
        .into_iter()
        .filter_map(|r| r.try_get::<String, _>("name").ok())
        .collect();

    if cols.is_empty() {
        return Ok(0);
    }

    let quoted_cols: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    let col_list = quoted_cols.join(", ");
    let placeholders: Vec<String> = (0..cols.len()).map(|_| "?".to_string()).collect();
    let placeholder_list = placeholders.join(", ");

    let select_sql = format!("SELECT {col_list} FROM \"{table}\";");
    let insert_sql = format!(
        "INSERT OR REPLACE INTO \"{table}\" ({col_list}) VALUES ({placeholder_list});"
    );

    let rows = sqlx::query(&select_sql)
        .fetch_all(source_pool.inner())
        .await?;

    let count = rows.len() as i64;
    if count == 0 {
        return Ok(0);
    }

    let mut tx = target_pool.inner().begin().await?;
    for row in rows {
        let mut q = sqlx::query(&insert_sql);
        for col in &cols {
            // Read as raw SQLite Value / Nullable string/blob/number representation
            if let Ok(val) = row.try_get::<Option<String>, _>(col.as_str()) {
                q = q.bind(val);
            } else if let Ok(val) = row.try_get::<Option<i64>, _>(col.as_str()) {
                q = q.bind(val);
            } else if let Ok(val) = row.try_get::<Option<f64>, _>(col.as_str()) {
                q = q.bind(val);
            } else if let Ok(val) = row.try_get::<Option<Vec<u8>>, _>(col.as_str()) {
                q = q.bind(val);
            } else {
                q = q.bind(Option::<String>::None);
            }
        }
        q.execute(&mut *tx).await?;
    }
    tx.commit().await?;

    Ok(count)
}

/// Package DBs are separate files, so FK parents (e.g. core `projects`) are mirrored in with their rows.
async fn ensure_table_with_parents(
    source_pool: &DbPool,
    target_pool: &DbPool,
    table: &str,
    report: &mut SplitReport,
    package: &str,
) -> Result<(), DbError> {
    let mut pending = vec![table.to_string()];
    let mut ordered: Vec<String> = Vec::new();
    while let Some(current) = pending.pop() {
        if ordered.contains(&current) {
            continue;
        }
        let parents: Vec<String> = sqlx::query(&format!("PRAGMA foreign_key_list(\"{current}\");"))
            .fetch_all(source_pool.inner())
            .await?
            .into_iter()
            .filter_map(|r| r.try_get::<String, _>("table").ok())
            .filter(|parent| parent != &current)
            .collect();
        ordered.push(current);
        pending.extend(parents);
    }
    for name in ordered.iter().rev() {
        ensure_table_schema(source_pool, target_pool, name).await?;
        if name != table {
            let count = copy_table_data(source_pool, target_pool, name).await?;
            report.packages.entry(package.to_string()).or_default().insert(name.clone(), count);
        }
    }
    Ok(())
}

async fn ensure_table_schema(
    source_pool: &DbPool,
    target_pool: &DbPool,
    table: &str,
) -> Result<(), DbError> {
    let exists = sqlx::query("SELECT 1 FROM sqlite_master WHERE type='table' AND name = ? LIMIT 1;")
        .bind(table)
        .fetch_optional(target_pool.inner())
        .await?
        .is_some();
    if exists {
        return Ok(());
    }
    let ddl: Option<String> = sqlx::query(
        "SELECT sql FROM sqlite_master WHERE type='table' AND name = ? LIMIT 1;",
    )
    .bind(table)
    .fetch_optional(source_pool.inner())
    .await?
    .and_then(|r| r.try_get("sql").ok());

    if let Some(create_sql) = ddl {
        sqlx::query(&create_sql)
            .execute(target_pool.inner())
            .await?;
    }

    // Also replicate indices for this table
    let indices: Vec<String> = sqlx::query(
        "SELECT sql FROM sqlite_master WHERE type='index' AND tbl_name = ? AND sql IS NOT NULL;",
    )
    .bind(table)
    .fetch_all(source_pool.inner())
    .await?
    .into_iter()
    .filter_map(|r| r.try_get::<String, _>("sql").ok())
    .collect();

    for idx_sql in indices {
        let _ = sqlx::query(&idx_sql)
            .execute(target_pool.inner())
            .await;
    }

    Ok(())
}
