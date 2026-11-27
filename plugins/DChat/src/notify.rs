//! Server-side notifications (upstream `MailboxMessageFoldListener`, `GroupMailboxFoldListener`,
//! `CallSignalNotifyListener`): a closed workspace still hears a message or a call.

use serde_json::{Value, json};

use crate::env::Env;

/// Raise the message notification after the fold; `None` keeps a silent group from alerting.
pub fn message(env: &dyn Env, topic: &str, author: &str, ts: &str, payload: &Value) {
    let body = match payload.get("file").filter(|f| !f.is_null()) {
        Some(_) => "Sent a file".to_string(),
        None => payload
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect(),
    };
    let title = env
        .query(
            "SELECT title FROM dchat_groups WHERE topic = ? LIMIT 1",
            &[topic],
        )
        .ok()
        .and_then(|rows| rows.first().and_then(|row| row.get("title").cloned()).filter(|n| !n.is_empty()))
        .unwrap_or_else(|| "DChat".to_string());

    let _ = env.notify_send(&json!({
        "kind": "message",
        "dedupe_key": format!("{topic}:{author}:{ts}"),
        "group_key": topic,
        "title": title,
        "body": body,
        "intent": { "slug": "dchat", "args": { "topic": topic } },
    }));
}

/// A group message alerts under the group's own title.
pub fn group_message(env: &dyn Env, title: &str, topic: &str, author: &str, ts: &str, payload: &Value) {
    let body = match payload.get("file").filter(|f| !f.is_null()) {
        Some(_) => "Sent a file".to_string(),
        None => payload
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect(),
    };
    let _ = env.notify_send(&json!({
        "kind": "message",
        "dedupe_key": format!("{topic}:{author}:{ts}"),
        "group_key": topic,
        "title": title,
        "body": body,
        "intent": { "slug": "dchat", "args": { "topic": topic } },
    }));
}

/// Incoming WebRTC signal: an offer rings, and an answer/rejection/hangup stops the ringtone.
pub fn signal(env: &dyn Env, frame: &Value) {
    if frame.get("type").and_then(Value::as_str) != Some("signal") {
        return;
    }
    let Some(data) = frame.get("data") else { return };
    let from = frame.get("from").and_then(Value::as_str).unwrap_or("peer");
    match data.get("t").and_then(Value::as_str) {
        Some("answer" | "reject" | "hangup") => env.stop_ringtone(),
        Some("offer") => {
            let kind = match data.get("kind").and_then(Value::as_str) {
                Some("screen") => "screen share",
                Some("voice") => "voice call",
                _ => "video call",
            };
            let _ = env.notify_send(&json!({
                "kind": "call",
                "priority": "high",
                "dedupe_key": format!("call:{from}:{}", env.now().timestamp_millis()),
                "group_key": "call",
                "title": "Incoming DChat call",
                "body": format!("Incoming {kind}"),
                "intent": { "slug": "dchat" },
                "meta": { "duration_ms": 60000 },
            }));
        }
        _ => {}
    }
}
