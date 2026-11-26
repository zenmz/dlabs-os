//! Small shared helpers: Laravel timestamps, cache and rate limiter on the package KV, random markers.

use crate::host::host;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;

pub const TS: &str = "%Y-%m-%d %H:%M:%S";

pub fn now_ts() -> String {
    host().now().format(TS).to_string()
}

pub fn ts(dt: DateTime<Utc>) -> String {
    dt.format(TS).to_string()
}

pub fn parse_ts(s: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, TS)
        .ok()
        .map(|n| Utc.from_utc_datetime(&n))
        .or_else(|| DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc)))
}

/// Carbon toIso8601String(): `2026-11-25T10:00:00+00:00`.
pub fn iso8601(s: &str) -> Option<String> {
    parse_ts(s).map(|d| d.format("%Y-%m-%dT%H:%M:%S+00:00").to_string())
}

/// Seconds until the end of today (Laravel `now()->endOfDay()` TTL).
pub fn ttl_end_of_day() -> u64 {
    let now = host().now();
    let end = now.date_naive().and_hms_opt(23, 59, 59).map(|n| Utc.from_utc_datetime(&n)).unwrap_or(now);
    (end - now).num_seconds().max(1) as u64
}

pub fn today() -> String {
    host().now().format("%Y-%m-%d").to_string()
}

pub fn cache_get(key: &str) -> Option<Value> {
    host().kv_get(&format!("cache:{key}")).and_then(|s| serde_json::from_str(&s).ok())
}

pub fn cache_put(key: &str, value: &Value, ttl: Option<u64>) {
    let _ = host().kv_set(&format!("cache:{key}"), &value.to_string(), ttl);
}

pub fn cache_float(key: &str) -> f64 {
    cache_get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// Laravel `Cache::add`: stores only when the key is absent; true when it stored.
pub fn cache_put_new(key: &str, value: &Value, ttl: Option<u64>) -> bool {
    if host().kv_get(&format!("cache:{key}")).is_some() {
        return false;
    }
    cache_put(key, value, ttl);
    true
}

pub fn cache_forget(key: &str) {
    let _ = host().kv_delete(&format!("cache:{key}"));
}

/// Adds to a per-day float accumulator that expires at the end of the day.
pub fn cache_add(key: &str, amount: f64) {
    let total = cache_float(key) + amount;
    cache_put(key, &Value::from(total), Some(ttl_end_of_day()));
}

/// Laravel RateLimiter: attempts counter plus a timer key holding the window end.
pub struct RateLimiter;

impl RateLimiter {
    fn timer(key: &str) -> Option<i64> {
        host().kv_get(&format!("rl:{key}:timer")).and_then(|s| s.parse().ok())
    }

    fn attempts(key: &str) -> i64 {
        host().kv_get(&format!("rl:{key}")).and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    pub fn too_many_attempts(key: &str, max: i64) -> bool {
        let now = host().now().timestamp();
        match Self::timer(key) {
            Some(end) if end > now => Self::attempts(key) >= max,
            _ => false,
        }
    }

    pub fn hit(key: &str, decay: i64) {
        let h = host();
        let now = h.now().timestamp();
        let active = Self::timer(key).is_some_and(|end| end > now);
        if !active {
            let _ = h.kv_set(&format!("rl:{key}:timer"), &(now + decay).to_string(), Some(decay as u64));
            let _ = h.kv_set(&format!("rl:{key}"), "1", Some(decay as u64));
            return;
        }
        let ttl = (Self::timer(key).unwrap_or(now + decay) - now).max(1) as u64;
        let _ = h.kv_set(&format!("rl:{key}"), &(Self::attempts(key) + 1).to_string(), Some(ttl));
    }

    pub fn available_in(key: &str) -> i64 {
        let now = host().now().timestamp();
        Self::timer(key).map(|end| (end - now).max(0)).unwrap_or(0)
    }
}

/// PHP `bin2hex(random_bytes(6))`.
pub fn random_hex6() -> String {
    let b = uuid::Uuid::new_v4().into_bytes();
    b[..6].iter().map(|x| format!("{x:02x}")).collect()
}

/// PHP mb_substr(s, 0, n).
pub fn mb_substr(s: &str, start: usize, len: usize) -> String {
    s.chars().skip(start).take(len).collect()
}

pub fn mb_strlen(s: &str) -> usize {
    s.chars().count()
}

/// Replaces `@` not preceded by a letter or digit with the full-width `＠` (PHP `(?<![\p{L}\p{N}])@`).
pub fn neutralize_at(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c == '@' && !prev.is_some_and(|p| p.is_alphanumeric()) {
            out.push('＠');
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

/// JSON encoding like PHP json_encode with JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES|JSON_PRETTY_PRINT (4-space indent).
pub fn pretty_json(v: &Value) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    if serde::Serialize::serialize(v, &mut ser).is_err() {
        return String::new();
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// array_filter($a, fn ($v) => $v !== null) on an object.
pub fn drop_nulls(mut v: Value) -> Value {
    if let Value::Object(m) = &mut v {
        m.retain(|_, x| !x.is_null());
    }
    v
}
