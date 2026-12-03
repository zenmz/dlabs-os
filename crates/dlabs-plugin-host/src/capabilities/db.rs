use sqlx::{Column, Row, SqlitePool};
use std::path::Path;
use tracing::{debug, info};

use crate::capabilities::bindings::dlabsos::plugin::db::QueryRow;

/// Initialize internal tables (`_migrations` and `_kv`) on a package database.
pub async fn init_db(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS _migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT UNIQUE NOT NULL,
            applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE IF NOT EXISTS _kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            expires_at INTEGER
        );",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to initialize database tables: {e}"))?;

    Ok(())
}

/// Statements of a migration script: `;` ends a statement only outside quotes and `--` / `/* */` comments,
/// which are dropped.
pub fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut chars = sql.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            current.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                current.push(c);
            }
            '-' if chars.peek() == Some(&'-') => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        current.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for skipped in chars.by_ref() {
                    if prev == '*' && skipped == '/' {
                        break;
                    }
                    prev = skipped;
                }
                current.push(' ');
            }
            ';' => {
                let stmt = current.trim();
                if !stmt.is_empty() {
                    statements.push(stmt.to_string());
                }
                current.clear();
            }
            _ => current.push(c),
        }
    }
    let tail = current.trim();
    if !tail.is_empty() {
        statements.push(tail.to_string());
    }
    statements
}

/// Apply unapplied SQL migrations from `migrations_dir` in alphabetical order inside transactions.
pub async fn run_migrations(pool: &SqlitePool, migrations_dir: &Path) -> Result<usize, String> {
    init_db(pool).await?;

    if !migrations_dir.exists() {
        debug!(dir = ?migrations_dir, "Migrations directory does not exist, skipping");
        return Ok(0);
    }

    let mut entries = tokio::fs::read_dir(migrations_dir)
        .await
        .map_err(|e| format!("Failed to read migrations directory: {e}"))?;

    let mut sql_files = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
        let path = entry.path();
        if path.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some("sql")
            && let Some(file_name) = path.file_name().and_then(|n| n.to_str())
        {
            sql_files.push((file_name.to_string(), path));
        }
    }

    sql_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut applied_count = 0;
    for (name, path) in sql_files {
        let already_applied: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM _migrations WHERE name = ?)")
                .bind(&name)
                .fetch_one(pool)
                .await
                .map_err(|e| format!("Failed to check migration status for {name}: {e}"))?;

        if !already_applied {
            let sql = tokio::fs::read_to_string(&path)
                .await
                .map_err(|e| format!("Failed to read migration {name}: {e}"))?;

            let mut tx = pool
                .begin()
                .await
                .map_err(|e| format!("Failed to begin transaction for {name}: {e}"))?;

            for stmt in split_sql_statements(&sql) {
                sqlx::query(&stmt)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Failed executing statement in {name}: {e}"))?;
            }

            sqlx::query("INSERT INTO _migrations (name) VALUES (?)")
                .bind(&name)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Failed recording migration {name}: {e}"))?;

            tx.commit()
                .await
                .map_err(|e| format!("Failed committing migration {name}: {e}"))?;

            applied_count += 1;
            info!(migration = %name, "Applied package migration successfully");
        }
    }

    Ok(applied_count)
}

/// Execute a SQL query returning rows against the package SQLite database.
pub async fn query_sqlite(
    pool: &SqlitePool,
    sql: &str,
    params: &[String],
) -> Result<Vec<QueryRow>, String> {
    let mut q = sqlx::query(sql).persistent(false);
    for param in params {
        q = q.bind(param);
    }

    let rows = q.fetch_all(pool).await.map_err(|e| e.to_string())?;
    let mut result = Vec::with_capacity(rows.len());

    for row in rows {
        let columns: Vec<String> = row.columns().iter().map(|c| c.name().to_string()).collect();
        let mut values = Vec::with_capacity(columns.len());

        for i in 0..columns.len() {
            let val_str = if let Ok(s) = row.try_get::<String, _>(i) {
                s
            } else if let Ok(n) = row.try_get::<i64, _>(i) {
                n.to_string()
            } else if let Ok(f) = row.try_get::<f64, _>(i) {
                f.to_string()
            } else if let Ok(b) = row.try_get::<bool, _>(i) {
                b.to_string()
            } else if let Ok(bytes) = row.try_get::<Vec<u8>, _>(i) {
                String::from_utf8_lossy(&bytes).to_string()
            } else {
                String::new()
            };
            values.push(val_str);
        }

        result.push(QueryRow { columns, values });
    }

    Ok(result)
}

/// Execute a SQL mutation returning the number of affected rows.
pub async fn execute_sqlite(
    pool: &SqlitePool,
    sql: &str,
    params: &[String],
) -> Result<u64, String> {
    let mut q = sqlx::query(sql);
    for param in params {
        q = q.bind(param);
    }

    let res = q.execute(pool).await.map_err(|e| e.to_string())?;
    Ok(res.rows_affected())
}

/// Execute multiple SQL statements sequentially in a single transaction.
pub async fn batch_sqlite(pool: &SqlitePool, statements: &[String]) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for stmt in statements {
        let trimmed = stmt.trim();
        if !trimmed.is_empty() {
            sqlx::query(trimmed)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}
