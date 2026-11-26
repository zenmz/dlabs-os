//! Read-only registry of dated items packages publish for the owner's calendar view; each source is read on its own.

use crate::error::{AgentMeshError, MeshResult};
use crate::support::truncate;
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

pub const ITEMS_MAX: usize = 500;
pub const OPEN_INTENT_MAX_BYTES: usize = 2048;

/// Items between two ISO-8601 bounds; an error marks the source unavailable.
pub type ScheduleSourceFn = Arc<dyn Fn(String, String) -> BoxFuture<'static, Result<Vec<Value>, String>> + Send + Sync>;

#[derive(Default)]
pub struct ScheduleSources {
    sources: RwLock<BTreeMap<String, (String, ScheduleSourceFn)>>,
}

impl std::fmt::Debug for ScheduleSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduleSources").finish_non_exhaustive()
    }
}

fn is_source_id(id: &str) -> bool {
    let Some((pkg, name)) = id.split_once('.') else { return false };
    let mut first = pkg.bytes();
    matches!(first.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && first.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// An ISO-8601 date (`2026-11-30`) or date-time with offset (`Z` or `±hh:mm`).
fn is_time(value: Option<&Value>) -> bool {
    let Some(s) = value.and_then(Value::as_str) else { return false };
    if s.len() == 10 {
        return chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok();
    }
    let s = s.strip_suffix('Z').map_or_else(|| s.to_string(), |rest| format!("{rest}+00:00"));
    let zone_ok = s.len() > 6 && matches!(s.as_bytes()[s.len() - 6], b'+' | b'-') && s.as_bytes()[s.len() - 3] == b':';
    zone_ok
        && ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%dT%H:%M:%S%:z", "%Y-%m-%dT%H:%M:%S%.f%:z"]
            .iter()
            .any(|fmt| chrono::DateTime::parse_from_str(&s, fmt).is_ok())
}

/// `{ref, title, all_day, starts_at|due_date, ends_at?, status?, open_intent}`; anything else is dropped.
fn clean(item: &Value) -> Option<Value> {
    let obj = item.as_object()?;
    let reference = obj.get("ref")?.as_str()?;
    let title = obj.get("title")?.as_str()?;
    let all_day = obj.get("all_day")?.as_bool()?;
    let intent = obj.get("open_intent").filter(|v| v.is_object() || v.is_array())?;
    let when = if is_time(obj.get("starts_at")) {
        ("starts_at", obj["starts_at"].clone())
    } else if is_time(obj.get("due_date")) {
        ("due_date", obj["due_date"].clone())
    } else {
        return None;
    };
    let ends_at = obj.get("ends_at").filter(|v| !v.is_null());
    if ends_at.is_some() && !is_time(ends_at) {
        return None;
    }
    if intent.to_string().len() > OPEN_INTENT_MAX_BYTES {
        return None;
    }
    let mut out = Map::new();
    out.insert("ref".into(), json!(truncate(reference, 128)));
    out.insert("title".into(), json!(truncate(title, 255)));
    out.insert("all_day".into(), json!(all_day));
    out.insert(when.0.into(), when.1);
    if let Some(end) = ends_at {
        out.insert("ends_at".into(), end.clone());
    }
    if let Some(status) = obj.get("status").and_then(Value::as_str) {
        out.insert("status".into(), json!(truncate(status, 32)));
    }
    out.insert("open_intent".into(), intent.clone());
    Some(Value::Object(out))
}

impl ScheduleSources {
    /// # Errors
    /// An id that is not `{package}.{name}`.
    pub fn register(&self, id: &str, label: &str, items_between: ScheduleSourceFn) -> MeshResult<()> {
        if !is_source_id(id) {
            return Err(AgentMeshError::Invalid(format!("Schedule source id must be {{package}}.{{name}}: {id}")));
        }
        if let Ok(mut sources) = self.sources.write() {
            sources.insert(id.to_string(), (label.to_string(), items_between));
        }
        Ok(())
    }

    /// `[{id, label}]` sorted by id.
    #[must_use]
    pub fn list(&self) -> Vec<Value> {
        self.sources
            .read()
            .map(|s| s.iter().map(|(id, (label, _))| json!({ "id": id, "label": label })).collect())
            .unwrap_or_default()
    }

    /// `{status: ok|unavailable, items}`.
    pub async fn items_from(&self, id: &str, from: &str, to: &str) -> Value {
        let source = self.sources.read().ok().and_then(|s| s.get(id).map(|(_, f)| f.clone()));
        let Some(source) = source else { return json!({ "status": "unavailable", "items": [] }) };
        match source(from.to_string(), to.to_string()).await {
            Ok(items) => {
                let items: Vec<Value> = items.iter().filter_map(clean).take(ITEMS_MAX).collect();
                json!({ "status": "ok", "items": items })
            }
            Err(error) => {
                tracing::warn!(source = id, %error, "schedule source failed");
                json!({ "status": "unavailable", "items": [] })
            }
        }
    }
}
