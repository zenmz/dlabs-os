//! Row helpers over the package SQLite hostcalls (values arrive as strings; NULL arrives as "").

use dlabs_plugin_sdk::capabilities::db::DbRow;
use serde_json::{Value, json};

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

/// `?, ?, ?` for an `IN (...)` list; an empty list becomes a never-matching `''`.
pub fn placeholders(count: usize) -> String {
    if count == 0 {
        return "''".to_string();
    }
    vec!["?"; count].join(", ")
}

/// Eloquent `freshTimestamp()` format so rows read like the Laravel ones.
pub fn now_stamp() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Every column as a JSON value; the hostcall renders NULL as "", which becomes `null`.
pub fn row_json(row: &DbRow) -> Value {
    let mut map = serde_json::Map::new();
    for (index, column) in row.columns.iter().enumerate() {
        let value = row.values.get(index).map(String::as_str).unwrap_or_default();
        map.insert(column.clone(), if value.is_empty() { Value::Null } else { json!(value) });
    }
    Value::Object(map)
}

pub fn count(sql: &str, params: &[&str]) -> Result<i64, String> {
    let rows = dlabs_plugin_sdk::capabilities::db::query(sql, params)?;
    Ok(rows.first().and_then(|r| r.values.first()).and_then(|v| v.parse().ok()).unwrap_or(0))
}
