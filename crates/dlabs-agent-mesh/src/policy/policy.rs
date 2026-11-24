use super::decision::{PolicyDecision, PolicyRequest};
use super::overrides::{ContactOverrides, PrivateProjects, RepoBindings};
use crate::refusal_reason::RefusalReason;
use crate::registry::capability::CapabilityMode;
use crate::registry::AgentRegistry;
use crate::roster::ProjectRoster;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const MAX_REQUESTS_PER_MINUTE: usize = 6;
pub const MAX_ACTIONS_PER_DAY: usize = 20;

/// Rate limiting tracker matching `App\AgentMesh\Policy\MeshRateLimits`.
#[derive(Debug, Default)]
pub struct MeshRateLimits {
    minute_requests: RwLock<HashMap<String, Vec<i64>>>,
    daily_actions: RwLock<HashMap<String, Vec<i64>>>,
}

impl MeshRateLimits {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check_minute(&self, sender: &str, now: i64) -> bool {
        let mut map = match self.minute_requests.write() {
            Ok(m) => m,
            Err(_) => return false,
        };
        let timestamps = map.entry(sender.to_string()).or_default();
        timestamps.retain(|&t| t > now - 60);

        if timestamps.len() >= MAX_REQUESTS_PER_MINUTE {
            false
        } else {
            timestamps.push(now);
            true
        }
    }

    pub fn check_daily(&self, sender: &str, kind: &str, now: i64) -> bool {
        if kind != "action" && kind != "assign" {
            return true;
        }

        let mut map = match self.daily_actions.write() {
            Ok(m) => m,
            Err(_) => return false,
        };
        let timestamps = map.entry(sender.to_string()).or_default();
        timestamps.retain(|&t| t > now - 86400);

        if timestamps.len() >= MAX_ACTIONS_PER_DAY {
            false
        } else {
            timestamps.push(now);
            true
        }
    }
}

/// Inbound policy decider matching `App\AgentMesh\Policy\AgentPolicy`.
pub struct AgentPolicy {
    pub roster: Arc<ProjectRoster>,
    pub overrides: Arc<ContactOverrides>,
    pub private: Arc<PrivateProjects>,
    pub repo_bindings: Arc<RepoBindings>,
    pub registry: Arc<AgentRegistry>,
    pub limits: Arc<MeshRateLimits>,
    pub enabled: RwLock<bool>,
    pub in_focus: RwLock<bool>,
}

impl std::fmt::Debug for AgentPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentPolicy").finish()
    }
}

impl AgentPolicy {
    pub fn new(
        roster: Arc<ProjectRoster>,
        overrides: Arc<ContactOverrides>,
        private: Arc<PrivateProjects>,
        repo_bindings: Arc<RepoBindings>,
        registry: Arc<AgentRegistry>,
    ) -> Self {
        Self {
            roster,
            overrides,
            private,
            repo_bindings,
            registry,
            limits: Arc::new(MeshRateLimits::new()),
            enabled: RwLock::new(true),
            in_focus: RwLock::new(false),
        }
    }

    pub fn set_focus(&self, in_focus: bool) {
        if let Ok(mut f) = self.in_focus.write() {
            *f = in_focus;
        }
    }

    pub fn preflight(&self, sender: &str, now: i64) -> Option<RefusalReason> {
        if !self.limits.check_minute(sender, now) {
            return Some(RefusalReason::Rate);
        }

        if self.overrides.is_blocked(sender) {
            return Some(RefusalReason::Blocked);
        }

        None
    }

    pub fn decide_member(&self, req: &PolicyRequest, now: i64) -> Option<RefusalReason> {
        if !self.roster.is_member(&req.sender, &req.project) {
            return Some(RefusalReason::NotMember);
        }

        if !self.limits.check_daily(&req.sender, &req.kind, now) {
            return Some(RefusalReason::Rate);
        }

        None
    }

    pub fn decide(&self, req: &PolicyRequest, now: i64) -> PolicyDecision {
        if let Some(reason) = self.preflight(&req.sender, now) {
            return PolicyDecision::refuse(reason);
        }

        if let Some(reason) = self.decide_member(req, now) {
            return PolicyDecision::refuse(reason);
        }

        if req.kind == "assign" {
            return PolicyDecision::queue(None);
        }

        let cap = match self.registry.capability(&req.capability_id) {
            Some(c) => c,
            None => return PolicyDecision::unavailable(),
        };

        if cap.owner_only {
            return PolicyDecision::unavailable();
        }

        let expected_mode = if req.kind == "ask" {
            CapabilityMode::Read
        } else {
            CapabilityMode::Action
        };

        if cap.mode != expected_mode {
            return PolicyDecision::unavailable();
        }

        // Private project check (core.presence is exempt)
        if self.private.is_private(&req.project) && req.capability_id != "core.presence" {
            return PolicyDecision::refuse(RefusalReason::Private);
        }

        // Focus check (reads only, core.presence is exempt)
        if cap.mode == CapabilityMode::Read
            && req.capability_id != "core.presence"
            && self.in_focus.read().map(|g| *g).unwrap_or(false)
        {
            return PolicyDecision::refuse(RefusalReason::Focus);
        }

        // Repo binding check
        let bound_path = self.repo_bindings.bound(&req.project);

        if cap.mode == CapabilityMode::Action {
            PolicyDecision::queue(bound_path)
        } else {
            PolicyDecision::allow(bound_path)
        }
    }

    pub fn decide_legacy(&self, sender: &str, now: i64) -> Option<RefusalReason> {
        if !self.enabled.read().map(|g| *g).unwrap_or(false) {
            return None;
        }

        if let Some(reason) = self.preflight(sender, now) {
            return Some(reason);
        }

        if self.roster.shared_projects(sender).is_empty() {
            return Some(RefusalReason::NotMember);
        }

        None
    }
}
