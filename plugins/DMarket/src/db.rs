//! Row helpers over the package SQLite hostcalls (values arrive as strings; NULL arrives as "").

use dlabs_plugin_sdk::capabilities::db::DbRow;
use serde_json::Value;

pub const VERIFY_VALID: &str = "valid";
pub const VERIFY_QUARANTINED: &str = "quarantined";

pub fn text(row: &DbRow, col: &str) -> String {
    row.get(col).unwrap_or_default().to_string()
}

/// Nullable text column; the hostcall renders NULL as an empty string.
pub fn opt_text(row: &DbRow, col: &str) -> Option<String> {
    row.get(col).filter(|v| !v.is_empty()).map(str::to_string)
}

pub fn int(row: &DbRow, col: &str) -> i64 {
    row.get(col).and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub fn opt_int(row: &DbRow, col: &str) -> Option<i64> {
    row.get(col).filter(|v| !v.is_empty()).and_then(|v| v.parse().ok())
}

/// JSON-encoded column; NULL/garbage reads as `Value::Null`.
pub fn json(row: &DbRow, col: &str) -> Value {
    row.get(col).and_then(|v| serde_json::from_str(v).ok()).unwrap_or(Value::Null)
}

/// `?, ?, ?` for an `IN (...)` list; an empty list becomes a never-matching `NULL`.
pub fn placeholders(count: usize) -> String {
    if count == 0 {
        return "NULL".to_string();
    }
    vec!["?"; count].join(", ")
}

/// Eloquent `freshTimestamp()` format so rows read like the Laravel ones.
pub fn now_stamp() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn count(sql: &str, params: &[&str]) -> Result<i64, String> {
    let rows = dlabs_plugin_sdk::capabilities::db::query(sql, params)?;
    Ok(rows.first().and_then(|r| r.values.first()).and_then(|v| v.parse().ok()).unwrap_or(0))
}
