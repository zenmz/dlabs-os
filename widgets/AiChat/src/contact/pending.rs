//! Messages waiting for one reply per conversation; only timestamps are kept, so no chat text lands in the cache.

use crate::host::host;
use crate::support::{cache_forget, cache_get, cache_put, cache_put_new};
use serde_json::{Value, json};

const TTL_SECONDS: u64 = 900;
// Longer than a runner needs to start and wait out a burst; after that a lost runner may be replaced.
const SCHEDULED_TTL_SECONDS: u64 = 180;
const SEEN_TTL_SECONDS: u64 = 7 * 86_400;

fn key(topic: &str) -> String {
    format!("ai-chat:proxy-pending:{topic}")
}

fn now_seconds() -> f64 {
    host().now().timestamp_millis() as f64 / 1000.0
}

/// True the first time a message is seen; gossip and mailbox deliver the same message more than once.
pub fn claim(topic: &str, author: &str, ts: i64) -> bool {
    cache_put_new(&format!("ai-chat:proxy-seen:{topic}:{author}:{ts}"), &Value::Bool(true), Some(SEEN_TTL_SECONDS))
}

/// True when the caller has to start a runner.
pub fn push(topic: &str, author: &str, ts: i64) -> bool {
    let mut pending = cache_get(&key(topic)).filter(Value::is_object).unwrap_or_else(|| json!({"author": author, "ts": []}));
    if let Some(list) = pending.get_mut("ts").and_then(Value::as_array_mut) {
        list.push(json!(ts));
    }
    pending["at"] = json!(now_seconds());
    cache_put(&key(topic), &pending, Some(TTL_SECONDS));
    cache_put_new(&format!("{}:scheduled", key(topic)), &Value::Bool(true), Some(SCHEDULED_TTL_SECONDS))
}

pub fn last_push_at(topic: &str) -> f64 {
    cache_get(&key(topic)).and_then(|p| p.get("at").and_then(Value::as_f64)).unwrap_or(0.0)
}

/// The waiting batch: its author and message timestamps.
pub fn pull(topic: &str) -> Option<(String, Vec<i64>)> {
    unschedule(topic);
    let pending = cache_get(&key(topic))?;
    cache_forget(&key(topic));
    let author = pending.get("author").and_then(Value::as_str)?.to_string();
    let ts = pending.get("ts").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect();
    Some((author, ts))
}

pub fn unschedule(topic: &str) {
    cache_forget(&format!("{}:scheduled", key(topic)));
}

/// The pending entry as stored (tests check no chat text is kept).
pub fn raw(topic: &str) -> Option<Value> {
    cache_get(&key(topic))
}
