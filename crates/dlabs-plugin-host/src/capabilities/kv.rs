use sqlx::SqlitePool;
use std::time::{SystemTime, UNIX_EPOCH};

/// Retrieve a value from the package KV store if not expired.
pub async fn kv_get(pool: &SqlitePool, key: &str) -> Option<String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let res: Result<Option<String>, _> = sqlx::query_scalar(
        "SELECT value FROM _kv WHERE key = ? AND (expires_at IS NULL OR expires_at > ?)",
    )
    .bind(key)
    .bind(now)
    .fetch_optional(pool)
    .await;

    res.ok().flatten()
}

/// Store a key-value pair with optional TTL in seconds.
pub async fn kv_set(
    pool: &SqlitePool,
    key: &str,
    value: &str,
    ttl_seconds: Option<u64>,
) -> Result<(), String> {
    let expires_at = ttl_seconds.map(|ttl| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        (now + ttl) as i64
    });

    sqlx::query(
        "INSERT INTO _kv (key, value, expires_at) VALUES (?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, expires_at = excluded.expires_at",
    )
    .bind(key)
    .bind(value)
    .bind(expires_at)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// Delete a key from the package KV store.
pub async fn kv_delete(pool: &SqlitePool, key: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM _kv WHERE key = ?")
        .bind(key)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}
