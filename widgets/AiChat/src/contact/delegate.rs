//! Owner settings for assistant replies to DChat contacts (`dchat_ai_delegate`), written by the core's delegate-config route.

use crate::host::host;
use serde_json::Value;

pub const OFF: &str = "off";
pub const AWAY: &str = "away";
pub const ALWAYS: &str = "always";

// Nodes that never chose a mode still have only this on/off flag.
const LEGACY_KEY: &str = "dchat_ai_delegate_enabled";
const KEY: &str = "dchat_ai_delegate";
const PRESENCE_KEY: &str = "desktop_presence";
const AWAY_AFTER_SECONDS: i64 = 1800;

fn setting_json(key: &str) -> Value {
    host().setting(key).and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or(Value::Null)
}

fn settings() -> Value {
    setting_json(KEY)
}

pub fn mode() -> &'static str {
    let stored = settings();
    if let Some(mode) = [OFF, AWAY, ALWAYS].into_iter().find(|m| stored.get("mode").and_then(Value::as_str) == Some(*m)) {
        return mode;
    }
    let legacy = match setting_json(LEGACY_KEY) {
        Value::Bool(b) => b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty() && s != "0" && s != "false",
        _ => false,
    };
    if legacy { AWAY } else { OFF }
}

pub fn enabled() -> bool {
    mode() != OFF
}

/// Text the assistant may repeat to any contact.
pub fn about() -> String {
    settings().get("about").and_then(Value::as_str).unwrap_or("").to_string()
}

/// Whether contacts who share a project may be told its progress.
pub fn progress() -> bool {
    settings().get("progress").and_then(Value::as_bool).unwrap_or(false)
}

pub fn timezone() -> String {
    settings().get("timezone").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or("UTC").to_string()
}

/// Locked screen, or no desktop heartbeat for half an hour.
pub fn is_away() -> bool {
    let presence = setting_json(PRESENCE_KEY);
    if presence.get("state").and_then(Value::as_str) == Some("locked") {
        return true;
    }
    let at = presence.get("at").and_then(Value::as_i64).unwrap_or(0);
    at == 0 || host().now().timestamp() - at > AWAY_AFTER_SECONDS
}

pub fn may_answer() -> bool {
    match mode() {
        ALWAYS => true,
        AWAY => is_away(),
        _ => false,
    }
}
