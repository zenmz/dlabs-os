//! Answering-node limits per peer (rate limiter) and package-owned policy gates.

use crate::policy::PolicyRequest;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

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
}
