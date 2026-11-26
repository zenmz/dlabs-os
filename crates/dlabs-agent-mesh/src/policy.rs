//! Decides every request from a peer on the answering node, from the verified sender and local state only;
//! plus the owner's switches it reads: per-contact deny, private projects, confirmed repo bindings, approval tokens.

use crate::AgentMesh;
use crate::audit::AuditEntry;
use crate::error::{AgentMeshError, MeshResult};
use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use crate::registry::Mode;
use crate::support::{db_now, db_time};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::path::Path;

pub const APPROVAL_TTL_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct PolicyRequest {
    pub sender: String,
    pub kind: String,
    pub project: ProjectRef,
    pub capability: String,
    pub args: Map<String, Value>,
    pub thread_id: Option<String>,
}

impl PolicyRequest {
    #[must_use]
    pub fn new(sender: &str, kind: &str, project: ProjectRef, capability: &str) -> Self {
        Self {
            sender: sender.to_string(),
            kind: kind.to_string(),
            project,
            capability: capability.to_string(),
            args: Map::new(),
            thread_id: None,
        }
    }

    #[must_use]
    pub fn with_args(mut self, args: Map<String, Value>) -> Self {
        self.args = args;
        self
    }

    #[must_use]
    pub fn with_thread(mut self, thread_id: Option<String>) -> Self {
        self.thread_id = thread_id;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub outcome: &'static str,
    pub reason: Option<RefusalReason>,
    pub repo_path: Option<String>,
}

impl PolicyDecision {
    #[must_use]
    pub fn allow(repo_path: Option<String>) -> Self {
        Self { outcome: "allow", reason: None, repo_path }
    }

    #[must_use]
    pub fn queue(repo_path: Option<String>) -> Self {
        Self { outcome: "queue", reason: None, repo_path }
    }

    #[must_use]
    pub fn refuse(reason: RefusalReason) -> Self {
        Self { outcome: "refuse", reason: Some(reason), repo_path: None }
    }

    #[must_use]
    pub fn unavailable() -> Self {
        Self { outcome: "unavailable", reason: None, repo_path: None }
    }

    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({ "outcome": self.outcome, "reason": self.reason.map(RefusalReason::as_str), "repo_path": self.repo_path })
    }
}

/// `git@host:org/repo.git`, `ssh://git@host/org/repo`, and `https://host/org/repo/` compare equal.
#[must_use]
pub fn normalize_remote(url: &str) -> String {
    let url = url.trim();
    let scp = url.split_once(':').filter(|(user_host, rest)| {
        let Some((user, host)) = user_host.split_once('@') else { return false };
        !user.is_empty()
            && user.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '-')
            && !host.is_empty()
            && !host.contains('/')
            && !rest.is_empty()
    });
    let mut url = match scp {
        Some((user_host, rest)) => format!("{}/{rest}", user_host.split_once('@').map_or("", |(_, h)| h)),
        None => {
            let lower = url.to_ascii_lowercase();
            match lower.find("://").filter(|i| lower[..*i].chars().all(|c| c.is_ascii_lowercase() || c == '+')) {
                Some(i) => {
                    let rest = &url[i + 3..];
                    let at = rest.find('@').filter(|a| !rest[..*a].contains('/'));
                    at.map_or_else(|| rest.to_string(), |a| rest[a + 1..].to_string())
                }
                None => url.to_string(),
            }
        }
    };
    while url.ends_with('/') {
        url.pop();
    }
    if url.to_ascii_lowercase().ends_with(".git") {
        url.truncate(url.len() - 4);
    }
    while url.ends_with('/') {
        url.pop();
    }
    match url.split_once('/') {
        Some((host, path)) => format!("{}/{path}", host.to_lowercase()),
        None => url.to_lowercase(),
    }
}

/// sha256 of the args with keys sorted, as the asker computes it.
#[must_use]
pub fn args_hash(args: &Map<String, Value>) -> String {
    let sorted: std::collections::BTreeMap<&String, &Value> = args.iter().collect();
    let encoded = serde_json::to_string(&sorted).unwrap_or_default();
    hex::encode(Sha256::digest(encoded.as_bytes()))
}

impl AgentMesh {
    // ---- owner switches ----

    /// # Errors
    /// Database failures.
    pub async fn deny_contact(&self, endpoint_id: &str) -> MeshResult<()> {
        sqlx::query(
            "INSERT INTO agent_contact_overrides (endpoint_id, override, created_at, updated_at) VALUES (?, 'deny', ?, ?)
             ON CONFLICT(endpoint_id) DO UPDATE SET override = 'deny', updated_at = excluded.updated_at",
        )
        .bind(endpoint_id)
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        sqlx::query("DELETE FROM agent_scoped_tokens WHERE sender = ?").bind(endpoint_id).execute(self.pool.inner()).await?;
        self.reload_blocked_cache().await
    }

    /// # Errors
    /// Database failures.
    pub async fn clear_contact(&self, endpoint_id: &str) -> MeshResult<()> {
        sqlx::query("DELETE FROM agent_contact_overrides WHERE endpoint_id = ?").bind(endpoint_id).execute(self.pool.inner()).await?;
        self.reload_blocked_cache().await
    }

    /// The owner's per-contact deny, from the cache every write refreshes.
    #[must_use]
    pub fn is_blocked(&self, endpoint_id: &str) -> bool {
        self.blocked_cache.read().is_ok_and(|b| b.contains(endpoint_id))
    }

    /// # Errors
    /// Database failures.
    pub async fn blocked(&self) -> MeshResult<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT endpoint_id FROM agent_contact_overrides WHERE override = 'deny'").fetch_all(self.pool.inner()).await?)
    }

    pub(crate) async fn reload_blocked_cache(&self) -> MeshResult<()> {
        let blocked = self.blocked().await?;
        if let Ok(mut cache) = self.blocked_cache.write() {
            *cache = blocked.into_iter().collect();
        }
        Ok(())
    }

    /// # Errors
    /// Database failures.
    pub async fn set_private(&self, project: &ProjectRef, private: bool) -> MeshResult<()> {
        if private {
            sqlx::query("INSERT OR IGNORE INTO agent_private_projects (project_key, created_at, updated_at) VALUES (?, ?, ?)")
                .bind(project.key())
                .bind(db_now())
                .bind(db_now())
                .execute(self.pool.inner())
                .await?;
            sqlx::query("DELETE FROM agent_scoped_tokens WHERE project_key = ?").bind(project.key()).execute(self.pool.inner()).await?;
        } else {
            sqlx::query("DELETE FROM agent_private_projects WHERE project_key = ?").bind(project.key()).execute(self.pool.inner()).await?;
        }
        Ok(())
    }

    /// # Errors
    /// Database failures.
    pub async fn is_private(&self, project: &ProjectRef) -> MeshResult<bool> {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_private_projects WHERE project_key = ?")
            .bind(project.key())
            .fetch_one(self.pool.inner())
            .await?;
        Ok(n > 0)
    }

    /// The owner-confirmed local path, only while the roster's repo hint is the one confirmed and the path exists.
    ///
    /// # Errors
    /// Database failures.
    pub async fn repo_bound(&self, project: &ProjectRef) -> MeshResult<Option<String>> {
        let row = sqlx::query("SELECT path, repo_hint_at_confirm FROM agent_repo_bindings WHERE project_key = ?")
            .bind(project.key())
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(row) = row else { return Ok(None) };
        let path: String = row.try_get("path").unwrap_or_default();
        let hint: Option<String> = row.try_get("repo_hint_at_confirm").unwrap_or(None);
        if hint != self.repo_of(project).await? || !Path::new(&path).is_dir() {
            return Ok(None);
        }
        Ok(Some(path))
    }

    /// A local checkout whose git remote matches the roster's repo hint (a suggestion only).
    ///
    /// # Errors
    /// Database failures.
    pub async fn repo_suggest(&self, project: &ProjectRef) -> MeshResult<Option<String>> {
        let Some(remote) = self.repo_of(project).await? else { return Ok(None) };
        let wanted = normalize_remote(&remote);
        if wanted.is_empty() {
            return Ok(None);
        }
        let paths: Vec<String> = sqlx::query_scalar("SELECT DISTINCT path FROM projects WHERE path IS NOT NULL AND path != ''")
            .fetch_all(self.pool.inner())
            .await
            .unwrap_or_default();
        for path in paths {
            let Ok(config) = std::fs::read_to_string(Path::new(&path).join(".git").join("config")) else { continue };
            let matched = config.lines().filter_map(|l| l.trim().strip_prefix("url")).any(|rest| {
                rest.trim_start().strip_prefix('=').is_some_and(|url| normalize_remote(url.trim()) == wanted)
            });
            if matched {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// # Errors
    /// `Invalid` when the path is not a directory.
    pub async fn repo_confirm(&self, project: &ProjectRef, path: &str) -> MeshResult<String> {
        let real = std::fs::canonicalize(path)
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| AgentMeshError::Invalid("The path is not a directory.".into()))?;
        let real = real.to_string_lossy().to_string();
        sqlx::query(
            "INSERT INTO agent_repo_bindings (project_key, path, repo_hint_at_confirm, created_at, updated_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(project_key) DO UPDATE SET path = excluded.path, repo_hint_at_confirm = excluded.repo_hint_at_confirm,
             updated_at = excluded.updated_at",
        )
        .bind(project.key())
        .bind(&real)
        .bind(self.repo_of(project).await?)
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        Ok(real)
    }

    /// # Errors
    /// Database failures.
    pub async fn repo_unbind(&self, project: &ProjectRef) -> MeshResult<()> {
        sqlx::query("DELETE FROM agent_repo_bindings WHERE project_key = ?").bind(project.key()).execute(self.pool.inner()).await?;
        Ok(())
    }

    /// `[{project_ref, title, repo_hint, bound, suggested}]` per roster, by title.
    ///
    /// # Errors
    /// Database failures.
    pub async fn repo_overview(&self) -> MeshResult<Vec<Value>> {
        let mut out = Vec::new();
        for roster in self.rosters().await? {
            let project = &roster.project;
            out.push(json!({
                "project_ref": project.to_value(),
                "title": roster.title,
                "repo_hint": self.repo_of(project).await?,
                "bound": self.repo_bound(project).await?,
                "suggested": self.repo_suggest(project).await?,
            }));
        }
        Ok(out)
    }

    // ---- approval tokens: one-shot, bound to (sender, corr_id, capability, args hash), valid 24 hours ----

    /// # Errors
    /// Database failures.
    pub async fn token_issue(&self, sender: &str, corr_id: &str, capability: &str, args_hash: &str) -> MeshResult<String> {
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let expires = db_time(chrono::Utc::now() + chrono::Duration::hours(APPROVAL_TTL_HOURS));
        sqlx::query(
            "INSERT INTO agent_approvals (token, sender, corr_id, capability, args_hash, expires_at, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(hex::encode(Sha256::digest(token.as_bytes())))
        .bind(sender)
        .bind(corr_id)
        .bind(capability)
        .bind(args_hash)
        .bind(expires)
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        Ok(token)
    }

    /// Marks the token used; true only for the first use of a valid token whose binding matches.
    ///
    /// # Errors
    /// Database failures.
    pub async fn token_consume(&self, token: &str, sender: &str, corr_id: &str, capability: &str, args_hash: &str) -> MeshResult<bool> {
        let done = sqlx::query(
            "UPDATE agent_approvals SET used_at = ?, updated_at = ? WHERE token = ? AND sender = ? AND corr_id = ?
             AND capability = ? AND args_hash = ? AND used_at IS NULL AND expires_at > ?",
        )
        .bind(db_now())
        .bind(db_now())
        .bind(hex::encode(Sha256::digest(token.as_bytes())))
        .bind(sender)
        .bind(corr_id)
        .bind(capability)
        .bind(args_hash)
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// # Errors
    /// Database failures.
    pub async fn token_prune(&self) -> MeshResult<u64> {
        let cutoff = db_time(chrono::Utc::now() - chrono::Duration::days(7));
        Ok(sqlx::query("DELETE FROM agent_approvals WHERE expires_at < ?").bind(cutoff).execute(self.pool.inner()).await?.rows_affected())
    }

    // ---- the policy ----

    /// An unreadable contact directory is an error, so the frame is replayed instead of the sender being taken for a stranger.
    ///
    /// # Errors
    /// `Retry` when the directory cannot be read.
    pub async fn is_known(&self, sender: &str) -> MeshResult<bool> {
        let contacts = self.node.contacts().await.map_err(AgentMeshError::Retry)?;
        Ok(contacts.iter().any(|c| c == sender))
    }

    /// First checks for any request, before anything is stored: a per-minute limit that also counts refusals, then deny.
    #[must_use]
    pub fn preflight(&self, sender: &str) -> Option<RefusalReason> {
        if !self.limits.minute(sender) {
            return Some(RefusalReason::Rate);
        }
        self.is_blocked(sender).then_some(RefusalReason::Blocked)
    }

    /// After `preflight()`, the checks every request passes, `thread.ask` included: roster, then daily limits.
    ///
    /// # Errors
    /// Database failures.
    pub async fn decide_member(&self, request: &PolicyRequest) -> MeshResult<Option<RefusalReason>> {
        if !self.is_member(&request.sender, &request.project).await? {
            return Ok(Some(RefusalReason::NotMember));
        }
        Ok((!self.limits.daily(&request.sender, &request.kind)).then_some(RefusalReason::Rate))
    }

    /// # Errors
    /// Database failures.
    pub async fn decide(&self, request: &PolicyRequest) -> MeshResult<PolicyDecision> {
        if let Some(reason) = self.decide_member(request).await? {
            return Ok(PolicyDecision::refuse(reason));
        }
        if request.kind == "assign" {
            return Ok(PolicyDecision::queue(None));
        }
        let mode = if request.kind == "ask" { Mode::Read } else { Mode::Action };
        let Some(capability) = self.registry.capability(&request.capability).filter(|c| !c.owner_only && c.mode == mode) else {
            return Ok(PolicyDecision::unavailable());
        };
        if let Some(reason) = self.standing(request, mode).await? {
            return Ok(PolicyDecision::refuse(reason));
        }

        let mut repo_path = None;
        if self.gates.is_repo_scoped(&request.capability) {
            if mode == Mode::Action && request.args.contains_key("repo") && !self.repo_matches(&request.project, request.args.get("repo")).await? {
                return Ok(PolicyDecision::refuse(RefusalReason::RepoMismatch));
            }
            repo_path = self.repo_bound(&request.project).await?;
            if repo_path.is_none() {
                return Ok(PolicyDecision::refuse(RefusalReason::RepoUnlinked));
            }
        }

        if self.gates.refuses(request) {
            return Ok(PolicyDecision::refuse(RefusalReason::PackageGate));
        }
        if capability.model && self.budget_exhausted() {
            return Ok(PolicyDecision::refuse(RefusalReason::Budget));
        }
        Ok(if mode == Mode::Action { PolicyDecision::queue(repo_path) } else { PolicyDecision::allow(repo_path) })
    }

    /// Checks whether a supplied `repo` argument matches the project roster's normalized remote URL.
    ///
    /// # Errors
    /// Database failures.
    pub async fn repo_matches(&self, project: &ProjectRef, arg: Option<&Value>) -> MeshResult<bool> {
        let remote = self.repo_of(project).await?;
        Ok(match (arg.and_then(Value::as_str), remote.as_deref()) {
            (Some(arg), Some(remote)) => normalize_remote(arg) == normalize_remote(remote),
            _ => false,
        })
    }

    /// State that can change while a request waits; checked again at approval.
    ///
    /// # Errors
    /// Database failures.
    pub async fn standing(&self, request: &PolicyRequest, mode: Mode) -> MeshResult<Option<RefusalReason>> {
        if request.capability != "core.presence" && self.is_private(&request.project).await? {
            return Ok(Some(RefusalReason::Private));
        }
        if mode == Mode::Read
            && request.capability != "core.presence"
            && !self.gates.is_focus_exempt(&request.capability)
            && self.in_focus().await?
        {
            return Ok(Some(RefusalReason::Focus));
        }
        Ok(None)
    }

    /// No contact budget is bound on this node, so it is never exhausted.
    #[must_use]
    pub fn budget_exhausted(&self) -> bool {
        false
    }

    /// Legacy `dagent/query` and `task_handover` carry no project_ref: with the mesh on, the sender must share at least
    /// one project; with it off they pass exactly as before the mesh existed. Synchronous: reads the in-memory caches.
    #[must_use]
    pub fn decide_legacy(&self, sender: &str) -> Option<RefusalReason> {
        if !self.enabled() {
            return None;
        }
        if let Some(reason) = self.preflight(sender) {
            return Some(reason);
        }
        (!self.shares_any_project(sender)).then_some(RefusalReason::NotMember)
    }

    /// Refusal rows go through the per-sender cap for dropped traffic, so a flooding contact cannot grow the log.
    ///
    /// # Errors
    /// Database failures.
    pub async fn audit_refusal(&self, entry: AuditEntry) -> MeshResult<()> {
        if self.limits.audit_drop(&entry.sender) {
            self.audit_record(entry).await?;
        }
        Ok(())
    }
}
