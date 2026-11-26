//! The recent 1:1 conversation, and shared project progress when given, as data blocks for the assistant.

use super::filter;
use crate::service::neutralize_mentions;
use crate::support::{mb_substr, random_hex6};
use chrono::TimeZone;
use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_MESSAGES: usize = 20;
const MAX_CHARS_PER_MESSAGE: usize = 1000;

fn js(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// `Y-m-d H:i` of a millisecond timestamp in `timezone` (UTC when unknown).
pub fn local_time(ts_millis: i64, timezone: &str) -> String {
    let utc = chrono::Utc.timestamp_opt(ts_millis.div_euclid(1000), 0).single().unwrap_or_default();
    match timezone.parse::<chrono_tz::Tz>() {
        Ok(tz) => utc.with_timezone(&tz).format("%Y-%m-%d %H:%M").to_string(),
        Err(_) => utc.format("%Y-%m-%d %H:%M").to_string(),
    }
}

/// `entries` are the doc entries of one 1:1 topic; `progress` holds one entry per shared project.
pub fn prompt(
    entries: &BTreeMap<String, String>,
    self_id: &str,
    author: &str,
    contact_name: &str,
    timezone: &str,
    progress: &[Value],
) -> String {
    let mut messages: Vec<(i64, &str, String)> = Vec::new();
    for (key, raw) in entries {
        let Some((from, ts)) = filter::parse_key(key) else { continue };
        if (from != self_id && from != author) || entries.contains_key(&format!("del:{from}:{ts}")) {
            continue;
        }
        let mut decoded = filter::decode(&Value::String(raw.clone()));
        let edit = entries.get(&format!("edit:{from}:{ts}")).map(|e| filter::decode(&Value::String(e.clone())));
        if let (Some(obj), Some(text)) = (decoded.as_object_mut(), edit.as_ref().and_then(|e| e.get("text")).and_then(Value::as_str)) {
            obj.insert("text".into(), Value::String(text.to_string()));
        }
        let Some(text) = filter::text(&decoded) else { continue };
        let role = if from == author {
            "contact"
        } else if decoded.get("origin").and_then(Value::as_str) == Some("ai_proxy") {
            "you"
        } else {
            "owner"
        };
        messages.push((ts, role, mb_substr(&text, 0, MAX_CHARS_PER_MESSAGE)));
    }
    messages.sort_by_key(|(ts, _, _)| *ts);

    // One JSON object per line: a contact cannot forge an owner line with a newline in their text.
    let skip = messages.len().saturating_sub(MAX_MESSAGES);
    let lines: Vec<String> = messages[skip..]
        .iter()
        .map(|(ts, from, text)| format!("{{\"from\":{},\"at\":{},\"text\":{}}}", js(from), js(&local_time(*ts, timezone)), js(text)))
        .collect();

    let tag = random_hex6();
    let header = format!("{{\"contact_name\":{}}}", js(&mb_substr(contact_name, 0, 80)));
    let body = neutralize_mentions(&format!("{header}\n{}", lines.join("\n")));

    let mut data = String::new();
    if !progress.is_empty() {
        let rows: Vec<String> = progress.iter().map(Value::to_string).collect();
        let rows = neutralize_mentions(&rows.join("\n"));
        data = format!("Progress of the projects this contact shares with the owner (marker {tag}p):\n<<<{tag}p\n{rows}\n{tag}p>>>\n");
    }
    format!("{data}DChat conversation (marker {tag}):\n<<<{tag}\n{body}\n{tag}>>>\nReply to the contact's newest messages.")
}
