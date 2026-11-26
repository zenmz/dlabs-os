//! Shared helpers: Laravel-compatible timestamps, model-like row JSON, and text truncation.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{Map, Value};
use sqlx::sqlite::SqliteRow;
use sqlx::{Column, Row, TypeInfo, ValueRef};

pub const DB_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// A timestamp as Laravel stores it in SQLite.
#[must_use]
pub fn db_time(at: DateTime<Utc>) -> String {
    at.format(DB_FORMAT).to_string()
}

#[must_use]
pub fn db_now() -> String {
    db_time(Utc::now())
}

#[must_use]
pub fn parse_db_time(value: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(value, DB_FORMAT)
        .ok()
        .or_else(|| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f").ok())
        .map(|n| n.and_utc())
        .or_else(|| DateTime::parse_from_rfc3339(value).ok().map(|d| d.with_timezone(&Utc)))
}

/// Carbon's `toISOString()`.
#[must_use]
pub fn iso(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// Carbon's `toIso8601String()` in UTC.
#[must_use]
pub fn iso8601(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

/// A stored timestamp re-encoded as `toISOString()`; unparseable values pass through.
#[must_use]
pub fn iso_from_db(value: &str) -> String {
    parse_db_time(value).map_or_else(|| value.to_string(), iso)
}

/// `mb_substr($text, 0, $max)`.
#[must_use]
pub fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// One row as an Eloquent `toArray()`: `json` columns decoded, `dates` as ISO strings, `bools` as booleans.
#[must_use]
pub fn row_json(row: &SqliteRow, json: &[&str], dates: &[&str], bools: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for (i, column) in row.columns().iter().enumerate() {
        let name = column.name();
        let value = match row.try_get_raw(i) {
            Ok(raw) if raw.is_null() => Value::Null,
            Ok(raw) => match raw.type_info().name() {
                "INTEGER" | "BOOLEAN" => row.try_get::<i64, _>(i).map_or(Value::Null, Value::from),
                "REAL" | "NUMERIC" => row
                    .try_get::<f64, _>(i)
                    .map(Value::from)
                    .or_else(|_| row.try_get::<i64, _>(i).map(Value::from))
                    .unwrap_or(Value::Null),
                _ => row.try_get::<String, _>(i).map_or(Value::Null, Value::String),
            },
            Err(_) => Value::Null,
        };
        let value = match value {
            Value::String(s) if json.contains(&name) => serde_json::from_str(&s).unwrap_or(Value::Null),
            Value::String(s) if dates.contains(&name) || name == "created_at" || name == "updated_at" => Value::String(iso_from_db(&s)),
            Value::Number(n) if bools.contains(&name) => Value::Bool(n.as_i64().unwrap_or(0) != 0),
            other => other,
        };
        out.insert(name.to_string(), value);
    }
    out
}

/// A fresh opaque id (Laravel `Str::uuid()`).
#[must_use]
pub fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `true` for `/^[A-Za-z0-9-]{8,64}$/` (corr ids and thread ids).
#[must_use]
pub fn is_corr_id(value: &str) -> bool {
    (8..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
