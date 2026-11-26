//! Which DChat doc entries may reach the AI provider.

use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAX_AGE_SECONDS: i64 = 600;
const MAX_CLOCK_SKEW_SECONDS: i64 = 120;

// Invites and key rotations carry group keys, so they are refused anywhere in the text, quoted copies included.
const SECRET_MARKERS: [&str; 2] = ["dchat:invite:", "dchat:groupkey:"];
const CARD_PREFIX: &str = "dlabsos:card:";

/// `msg:{author}:{ts}` → (author, ts).
pub fn parse_key(key: &str) -> Option<(String, i64)> {
    let rest = key.strip_prefix("msg:")?;
    let (author, ts) = rest.split_once(':')?;
    if author.is_empty() || ts.is_empty() || !ts.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((author.to_string(), ts.parse().ok()?))
}

/// A doc value: already an object, or the JSON string the doc stores.
pub fn decode(value: &Value) -> Value {
    match value {
        Value::String(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
        other => other.clone(),
    }
}

/// PHP `empty()`.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty() && s != "0",
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub fn is_truthy(value: &Value, field: &str) -> bool {
    truthy(value.get(field))
}

/// Sendable text of a doc entry, or None.
pub fn text(value: &Value) -> Option<String> {
    let value = decode(value);
    let text = value.get("text")?.as_str()?;
    if ["sys", "file", "deleted"].iter().any(|f| truthy(value.get(*f))) {
        return None;
    }
    let text = text.trim();
    let lowered = text.to_lowercase();
    if SECRET_MARKERS.iter().any(|m| lowered.contains(m)) || text.is_empty() || text.starts_with(CARD_PREFIX) {
        return None;
    }
    Some(text.to_string())
}

pub fn is_fresh(ts_millis: i64, now_seconds: i64) -> bool {
    let age = now_seconds - ts_millis.div_euclid(1000);
    (-MAX_CLOCK_SKEW_SECONDS..=MAX_AGE_SECONDS).contains(&age)
}

/// Same derivation as DChat `topicFor()`: sha256 of the sorted endpoint pair; any other topic is a group or another package's doc.
pub fn direct_topic(a: &str, b: &str) -> String {
    let mut pair = [a, b];
    pair.sort_unstable();
    hex::encode(Sha256::digest(pair.join(":").as_bytes()))
}

pub fn is_direct_topic(topic: &str, self_id: &str, author: &str) -> bool {
    !self_id.is_empty() && direct_topic(self_id, author) == topic
}
