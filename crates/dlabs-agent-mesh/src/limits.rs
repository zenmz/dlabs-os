//! Answering-node limits per peer (rate limiter) and package-owned policy gates.

use crate::policy::PolicyRequest;
use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub const AUDIT_MAX_ITEMS: usize = 100;
pub const AUDIT_MAX_ACS: usize = 200;
const AUDIT_MAX_TITLE: usize = 500;
const AUDIT_MAX_AC_TEXT: usize = 4000;
const AUDIT_MAX_SHORT: usize = 50;
const AUDIT_MAX_FLAGS: usize = 5;
pub const ACTIVITY_RANGE_MAX_DAYS: i64 = 367;
pub const READ_RANGE_MAX_DAYS: i64 = 92;

pub const REQUESTS_PER_MINUTE: usize = 6;
pub const ACTIONS_PER_DAY: usize = 20;
pub const ASSIGNS_PER_DAY: usize = 20;
pub const AUDIT_DROPS_PER_HOUR: usize = 30;

/// Fixed-window counters like Laravel's `RateLimiter`: a key allows `max` hits until its window, opened by the first hit, decays.
#[derive(Debug, Default)]
pub struct MeshRateLimits {
    windows: Mutex<HashMap<String, (Instant, usize)>>,
}

impl MeshRateLimits {
    /// Counts every request from the peer, refused ones included; false when over 6 per minute.
    pub fn minute(&self, sender: &str) -> bool {
        self.take(&format!("agent-mesh:req:{sender}"), REQUESTS_PER_MINUTE, 60)
    }

    /// Counts actions and assignments of a member; false when over the daily limit.
    pub fn daily(&self, sender: &str, kind: &str) -> bool {
        match kind {
            "action" => self.take(&format!("agent-mesh:action:{sender}"), ACTIONS_PER_DAY, 86400),
            "assign" => self.take(&format!("agent-mesh:assign:{sender}"), ASSIGNS_PER_DAY, 86400),
            _ => true,
        }
    }

    /// Caps audit rows for traffic that is dropped anyway (strangers, malformed, non-creator rosters).
    pub fn audit_drop(&self, sender: &str) -> bool {
        self.take(&format!("agent-mesh:audit-drop:{sender}"), AUDIT_DROPS_PER_HOUR, 3600)
    }

    fn take(&self, key: &str, max: usize, decay_secs: u64) -> bool {
        let Ok(mut windows) = self.windows.lock() else { return false };
        let now = Instant::now();
        let entry = windows.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(entry.0) >= Duration::from_secs(decay_secs) {
            *entry = (now, 0);
        }
        if entry.1 >= max {
            return false;
        }
        entry.1 += 1;
        true
    }
}

pub type GateFn = Arc<dyn Fn(&PolicyRequest) -> bool + Send + Sync>;

/// Package-owned checks layered on the policy: they can only refuse (`package_gate`), never allow what core refused.
#[derive(Default)]
pub struct PolicyGates {
    gates: RwLock<HashMap<String, Vec<GateFn>>>,
    repo_scoped: RwLock<HashSet<String>>,
    focus_exempt: RwLock<HashSet<String>>,
}

impl std::fmt::Debug for PolicyGates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolicyGates").finish_non_exhaustive()
    }
}

impl PolicyGates {
    /// `allows` returning false refuses.
    pub fn gate(&self, capability_id: &str, allows: GateFn) {
        if let Ok(mut gates) = self.gates.write() {
            gates.entry(capability_id.to_string()).or_default().push(allows);
        }
    }

    /// A capability that reads files, jailed to the project's confirmed repo.
    pub fn reads_repo(&self, capability_id: &str) {
        if let Ok(mut set) = self.repo_scoped.write() {
            set.insert(capability_id.to_string());
        }
    }

    /// A read still answered while the owner is in focus (e.g. free/busy); `core.presence` always is.
    pub fn focus_exempt(&self, capability_id: &str) {
        if let Ok(mut set) = self.focus_exempt.write() {
            set.insert(capability_id.to_string());
        }
    }

    #[must_use]
    pub fn is_focus_exempt(&self, capability_id: &str) -> bool {
        self.focus_exempt.read().is_ok_and(|s| s.contains(capability_id))
    }

    #[must_use]
    pub fn is_repo_scoped(&self, capability_id: &str) -> bool {
        self.repo_scoped.read().is_ok_and(|s| s.contains(capability_id))
    }

    #[must_use]
    pub fn refuses(&self, request: &PolicyRequest) -> bool {
        let gates: Vec<GateFn> = self.gates.read().map(|g| g.get(&request.capability).cloned().unwrap_or_default()).unwrap_or_default();
        gates.iter().any(|gate| !gate(request))
    }

    /// Installs the upstream validation gates and repo-scope rules for shipped package capabilities.
    pub fn install_default_gates(&self) {
        self.reads_repo("dcode.activity");
        self.reads_repo("dcode.schedule");
        self.reads_repo("dcode.audit_repo");
        self.register_rule("dcode.activity", "date_range", Some(ACTIVITY_RANGE_MAX_DAYS));
        self.register_rule("dproject.member_activity", "date_range", Some(READ_RANGE_MAX_DAYS));
        self.register_rule("dproject.schedule", "date_range", Some(READ_RANGE_MAX_DAYS));
        self.register_rule("dcode.audit_repo", "audit_items", None);
    }

    /// Binds one of the built-in manifest gate rules (`date_range`, `audit_items`) to `capability_id`.
    pub fn register_rule(&self, capability_id: &str, rule: &str, max_inclusive_days: Option<i64>) {
        match rule {
            "date_range" => {
                let max_days = max_inclusive_days.unwrap_or(READ_RANGE_MAX_DAYS).max(1);
                let default_days = if max_days >= ACTIVITY_RANGE_MAX_DAYS { 7 } else { 6 };
                self.gate(capability_id, Arc::new(move |req| validate_date_range(&req.args, default_days, max_days).is_ok()));
            }
            "audit_items" => {
                self.gate(capability_id, Arc::new(|req| validate_audit_items(req.args.get("items")).is_ok()));
            }
            _ => {}
        }
    }
}

fn parse_iso_date(value: Option<&Value>, field: &str) -> Result<Option<NaiveDate>, String> {
    let Some(val) = value else { return Ok(None) };
    if val.is_null() {
        return Ok(None);
    }
    let Some(raw) = val.as_str() else {
        return Err(format!("{field} must be a YYYY-MM-DD date."));
    };
    if raw.is_empty() {
        return Ok(None);
    }
    let b = raw.as_bytes();
    if b.len() != 10
        || !b[..4].iter().all(u8::is_ascii_digit)
        || b[4] != b'-'
        || !b[5..7].iter().all(u8::is_ascii_digit)
        || b[7] != b'-'
        || !b[8..10].iter().all(u8::is_ascii_digit)
    {
        return Err(format!("{field} must be a YYYY-MM-DD date."));
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("{field} is not a real date."))
}

/// Validates optional `since`/`until` ISO dates: forwards order and within `max_inclusive_days`.
///
/// # Errors
/// Descriptive validation failure matching upstream `ReadRange` / `ActivityRange`.
pub fn validate_date_range(args: &Map<String, Value>, default_days: i64, max_inclusive_days: i64) -> Result<(NaiveDate, NaiveDate), String> {
    let today = Utc::now().date_naive();
    let until = parse_iso_date(args.get("until"), "until")?.unwrap_or(today);
    let since = parse_iso_date(args.get("since"), "since")?.unwrap_or_else(|| until - ChronoDuration::days(default_days));
    if since > until {
        return Err("since must not be after until.".into());
    }
    if (until - since).num_days() >= max_inclusive_days {
        return Err(format!("The range may span at most {max_inclusive_days} days."));
    }
    Ok((since, until))
}

fn scalar_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        Some(Value::Bool(false)) | Some(Value::Null) | None => String::new(),
        Some(Value::Array(_) | Value::Object(_)) => String::new(),
    }
}

fn trunc_chars(text: String, max: usize) -> String {
    if text.chars().count() <= max { text } else { text.chars().take(max).collect() }
}

/// Validates `dcode.audit_repo` `items` argument matching upstream `AuditItems::validate`.
///
/// # Errors
/// Validation failure when empty, oversized, malformed, or containing duplicate `(requirement, ac.id)`.
pub fn validate_audit_items(items: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(Value::Array(list)) = items else {
        return Err("items must be a non-empty list.".into());
    };
    if list.is_empty() {
        return Err("items must be a non-empty list.".into());
    }
    if list.len() > AUDIT_MAX_ITEMS {
        return Err("Too many requirements.".into());
    }

    let mut clean = Vec::with_capacity(list.len());
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for item in list {
        let Some(obj) = item.as_object() else {
            return Err("Each item needs an ac list.".into());
        };
        let ac_slice: &[Value] = match obj.get("ac") {
            None | Some(Value::Null) => &[],
            Some(Value::Array(acs)) => acs.as_slice(),
            Some(_) => return Err("Each item needs an ac list.".into()),
        };
        let requirement = trunc_chars(scalar_text(obj.get("requirement")), AUDIT_MAX_TITLE);
        let mut clean_acs = Vec::with_capacity(ac_slice.len());
        for ac_val in ac_slice {
            let Some(ac_obj) = ac_val.as_object() else {
                return Err("Each ac must be an object.".into());
            };
            let id = trunc_chars(scalar_text(ac_obj.get("id")), AUDIT_MAX_SHORT);
            if !seen.insert((requirement.clone(), id.clone())) {
                return Err("Duplicate acceptance criterion.".into());
            }
            let text = trunc_chars(scalar_text(ac_obj.get("text")), AUDIT_MAX_AC_TEXT);
            clean_acs.push(json!({ "id": id, "text": text }));
        }
        let title = trunc_chars(scalar_text(obj.get("title")), AUDIT_MAX_TITLE);
        let flags: Vec<String> = match obj.get("flags") {
            Some(Value::Array(arr)) => arr.iter().take(AUDIT_MAX_FLAGS).map(|f| trunc_chars(scalar_text(Some(f)), AUDIT_MAX_SHORT)).collect(),
            _ => Vec::new(),
        };
        clean.push(json!({ "requirement": requirement, "title": title, "flags": flags, "ac": clean_acs }));
    }
    if seen.len() > AUDIT_MAX_ACS {
        return Err("Too many acceptance criteria.".into());
    }
    Ok(clean)
}
