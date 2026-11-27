//! Everything DChat needs from the kernel, behind one trait so the domain logic is testable natively.

use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;

pub type Row = HashMap<String, String>;

/// One package installed on this machine, read from its `manifest.json`.
#[derive(Debug, Clone)]
pub struct Installed {
    pub kind: String,
    pub slug: String,
    pub name: String,
    pub version: Option<String>,
    pub protected: bool,
    pub has_daemon: bool,
    pub has_frontend: bool,
}

impl Installed {
    /// One entry of the host `packages.list-installed` array.
    pub fn from_value(v: &Value) -> Option<Self> {
        let slug = v.get("slug")?.as_str()?.to_string();
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        Some(Installed {
            kind: v.get("kind").and_then(Value::as_str).unwrap_or("plugin").to_string(),
            name: v.get("name").and_then(Value::as_str).unwrap_or(&slug).to_string(),
            version: v.get("version").and_then(Value::as_str).map(str::to_string),
            protected: flag("protected"),
            has_daemon: flag("has_daemon"),
            has_frontend: flag("has_frontend"),
            slug,
        })
    }
}

#[derive(Debug, Clone)]
pub struct NodeCapabilities {
    pub kernel_version: String,
    pub frontend_build: bool,
    pub daemon_runner: bool,
    pub os: String,
}

impl NodeCapabilities {
    /// The host `packages.node-capabilities` object.
    pub fn from_value(v: &Value) -> Self {
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        NodeCapabilities {
            kernel_version: v.get("kernel_version").and_then(Value::as_str).unwrap_or_default().to_string(),
            frontend_build: flag("frontend_build"),
            daemon_runner: flag("daemon_runner"),
            os: v.get("os").and_then(Value::as_str).unwrap_or_default().to_string(),
        }
    }
}

pub trait Env {
    fn query(&self, sql: &str, params: &[&str]) -> Result<Vec<Row>, String>;
    fn execute(&self, sql: &str, params: &[&str]) -> Result<u64, String>;
    fn now(&self) -> DateTime<Utc>;
    fn random_hex(&self, bytes: usize) -> String;
    fn ulid(&self) -> String;

    /// Err when the P2P node is not reachable.
    fn endpoint_id(&self) -> Result<String, String>;
    fn mailbox_send(&self, recipient: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String>;
    fn blob_has(&self, hash: &str) -> bool;
    fn blob_pull(&self, peer: &str, hash: &str) -> Result<(), String>;
    fn blob_read(&self, hash: &str) -> Result<Vec<u8>, String>;
    /// Returns the kernel blob id.
    fn blob_send(&self, peer: &str, bytes: &[u8], mime: &str) -> Result<String, String>;
    fn blob_pin(&self, hash: &str, pinned: bool) -> Result<(), String>;
    /// The 1:1 ECDH key with `peer`.
    fn doc_set_key_peer(&self, topic: &str, peer: &str) -> Result<(), String>;
    fn doc_set_key_hex(&self, topic: &str, key_hex: &str) -> Result<(), String>;
    fn doc_put(&self, topic: &str, key: &str, value: &str) -> Result<(), String>;

    fn installed_packages(&self) -> Result<Vec<Installed>, String>;
    fn export_package(&self, kind: &str, slug: &str) -> Result<Vec<u8>, String>;
    /// Core installer, forced upgrade; returns `{slug, name, version, ...}`.
    fn import_package(&self, kind: &str, archive: &[u8]) -> Result<Value, String>;
    fn capabilities(&self) -> Result<NodeCapabilities, String>;

    fn file_write(&self, path: &str, bytes: &[u8]) -> Result<(), String>;
    fn file_read(&self, path: &str) -> Result<Vec<u8>, String>;
    fn file_delete(&self, path: &str);

    fn encrypt(&self, plain: &str) -> Result<String, String>;
    fn decrypt(&self, cipher: &str) -> Result<String, String>;

    /// Queue a package job `{slug}.{job}` with `payload`.
    fn enqueue(&self, job: &str, payload: &Value) -> Result<(), String>;
    /// Queue a unique package job keyed by `unique_key` so duplicates do not run twice.
    fn enqueue_unique(&self, job: &str, unique_key: &str, payload: &Value) -> Result<(), String> {
        let _ = unique_key;
        self.enqueue(job, payload)
    }
    fn log_warning(&self, message: &str, context: &Value);

    /// Stores a workspace notification; the kernel decides whether it also reaches the OS.
    fn notify_send(&self, _payload: &Value) -> Result<String, String> {
        Ok(String::new())
    }

    /// Stops the ringtone of an incoming call.
    fn stop_ringtone(&self) {}

    /// Configured user UI locale (`en` or `id`) for background job messages.
    fn locale(&self) -> String {
        "en".to_string()
    }
}

pub fn opt(row: &Row, col: &str) -> Option<String> {
    row.get(col).filter(|s| !s.is_empty()).cloned()
}

pub fn int(row: &Row, col: &str) -> i64 {
    row.get(col).and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// Laravel's stored timestamp format (`Y-m-d H:i:s`, UTC).
pub fn db_time(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Carbon `toIso8601String()` of a stored timestamp (Laravel `Y-m-d H:i:s` or RFC 3339).
pub fn iso(stored: Option<String>) -> Value {
    stored
        .and_then(|s| {
            chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S")
                .map(|n| n.and_utc())
                .ok()
                .or_else(|| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)))
        })
        .map(|t| Value::String(t.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()))
        .unwrap_or(Value::Null)
}
