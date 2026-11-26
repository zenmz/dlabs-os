//! Capabilities this node offers: agent cards, the handler of each capability, and owner-side async calls.

use crate::error::{AgentMeshError, MeshResult};
use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use crate::support::{db_now, db_time, parse_db_time};
use dlabs_db::DbPool;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

pub const ASYNC_MAX_MINUTES: u32 = 43200;
pub const DEFAULT_ASYNC_MINUTES: u32 = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Read,
    Action,
}

impl Mode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Action => "action",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read" => Some(Self::Read),
            "action" => Some(Self::Action),
            _ => None,
        }
    }
}

/// Who asks: the node owner, or a peer for one project (and optionally one thread).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub peer: Option<String>,
    pub project: Option<ProjectRef>,
    pub thread_id: Option<String>,
}

impl Caller {
    #[must_use]
    pub fn owner() -> Self {
        Self { peer: None, project: None, thread_id: None }
    }

    #[must_use]
    pub fn peer(endpoint_id: &str, project: ProjectRef, thread_id: Option<String>) -> Self {
        Self { peer: Some(endpoint_id.to_string()), project: Some(project), thread_id }
    }

    #[must_use]
    pub fn is_owner(&self) -> bool {
        self.peer.is_none()
    }
}

/// One call of a capability handler.
#[derive(Debug, Clone)]
pub struct AgentCall {
    pub capability: String,
    pub args: Map<String, Value>,
    pub caller: Caller,
    pub corr_id: String,
    pub question: Option<String>,
}

/// Result of `invoke()` or of a peer request.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentResult {
    pub status: String,
    pub corr_id: String,
    pub result: Option<Map<String, Value>>,
    pub reason: Option<RefusalReason>,
}

impl AgentResult {
    pub const FINAL: [&'static str; 7] = ["answered", "denied", "unavailable", "closed", "done", "rejected", "failed"];

    #[must_use]
    pub fn new(status: &str, corr_id: &str, result: Option<Map<String, Value>>, reason: Option<RefusalReason>) -> Self {
        Self { status: status.to_string(), corr_id: corr_id.to_string(), result, reason }
    }

    #[must_use]
    pub fn unavailable(corr_id: &str) -> Self {
        Self::new("unavailable", corr_id, None, None)
    }

    #[must_use]
    pub fn is_final(&self) -> bool {
        Self::FINAL.contains(&self.status.as_str())
    }

    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "status": self.status,
            "corr_id": self.corr_id,
            "result": self.result,
            "reason": self.reason.map(RefusalReason::as_str),
        })
    }
}

/// What a handler returns: a full result, structured fields (`text`, `data`, ...), or plain text.
#[derive(Debug, Clone)]
pub enum HandlerOutput {
    Result(AgentResult),
    Fields(Map<String, Value>),
    Text(String),
}

/// Handler failures with upstream meaning: keep the request queued, a final model failure, or anything else.
#[derive(Debug, Clone)]
pub enum HandlerError {
    AnswererUnavailable,
    AnswerFailed { reason: Option<RefusalReason>, cost: f64 },
    Failed(String),
}

pub type CapabilityHandler = Arc<dyn Fn(AgentCall) -> BoxFuture<'static, Result<HandlerOutput, HandlerError>> + Send + Sync>;

/// Metadata for a read-only MCP tool exposed only in isolated model sessions of this capability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScopedToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// One capability on an agent card.
#[derive(Clone)]
pub struct Capability {
    pub id: String,
    pub mode: Mode,
    pub model: bool,
    pub description: String,
    pub input_schema: Value,
    pub handler: CapabilityHandler,
    pub scoped_tools: Vec<ScopedToolSpec>,
    pub async_max_minutes: Option<u32>,
    pub peer_content: bool,
    pub owner_only: bool,
}

impl std::fmt::Debug for Capability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capability").field("id", &self.id).field("mode", &self.mode).finish_non_exhaustive()
    }
}

/// `{agent}.{name}` with `/^[a-z0-9][a-z0-9_-]*\.[a-z0-9_]+$/`.
#[must_use]
pub fn is_capability_id(id: &str) -> bool {
    let Some((agent, name)) = id.split_once('.') else { return false };
    let mut first = agent.bytes();
    matches!(first.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && first.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl Capability {
    /// # Errors
    /// An id that is not `{agent}.{name}`.
    pub fn new(id: &str, mode: Mode, model: bool, description: &str, handler: CapabilityHandler) -> MeshResult<Self> {
        if !is_capability_id(id) {
            return Err(AgentMeshError::Invalid(format!("Capability id must be {{agent}}.{{name}}: {id}")));
        }
        Ok(Self {
            id: id.to_string(),
            mode,
            model,
            description: description.to_string(),
            input_schema: json!({}),
            handler,
            scoped_tools: Vec::new(),
            async_max_minutes: None,
            peer_content: false,
            owner_only: false,
        })
    }

    #[must_use]
    pub fn scoped_tools(mut self, tools: Vec<ScopedToolSpec>) -> Self {
        self.scoped_tools = tools;
        self
    }

    #[must_use]
    pub fn peer_content(mut self, on: bool) -> Self {
        self.peer_content = on;
        self
    }

    #[must_use]
    pub fn owner_only(mut self, on: bool) -> Self {
        self.owner_only = on;
        self
    }

    /// # Errors
    /// A limit outside `1..=ASYNC_MAX_MINUTES`.
    pub fn async_max_minutes(mut self, minutes: u32) -> MeshResult<Self> {
        if !(1..=ASYNC_MAX_MINUTES).contains(&minutes) {
            return Err(AgentMeshError::Invalid(format!("Capability asyncMaxMinutes must be 1..{ASYNC_MAX_MINUTES}: {}", self.id)));
        }
        self.async_max_minutes = Some(minutes);
        Ok(self)
    }

    #[must_use]
    pub fn agent(&self) -> &str {
        self.id.split('.').next().unwrap_or_default()
    }

    #[must_use]
    pub fn async_minutes(&self, default: u32) -> u32 {
        self.async_max_minutes.unwrap_or(default)
    }

    #[must_use]
    pub fn announced(&self, default_async: u32) -> Value {
        let mut out = json!({ "id": self.id, "mode": self.mode.as_str(), "model": self.model });
        if self.mode == Mode::Action {
            out["async_max_minutes"] = json!(self.async_minutes(default_async));
        }
        out
    }
}

/// One package's agent on this node.
#[derive(Debug, Clone)]
pub struct AgentCard {
    pub agent: String,
    pub label: String,
    pub capabilities: Vec<Capability>,
}

impl AgentCard {
    #[must_use]
    pub fn new(agent: &str, label: &str, capabilities: Vec<Capability>) -> Self {
        Self { agent: agent.to_string(), label: label.to_string(), capabilities }
    }

    /// What peers see; owner-only capabilities are never announced.
    #[must_use]
    pub fn announced(&self, default_async: u32) -> Value {
        let caps: Vec<Value> = self.capabilities.iter().filter(|c| !c.owner_only).map(|c| c.announced(default_async)).collect();
        json!({ "agent": self.agent, "capabilities": caps })
    }
}

/// Every agent card registered on this node.
#[derive(Debug, Default)]
pub struct AgentRegistry {
    cards: RwLock<BTreeMap<String, AgentCard>>,
    default_async: u32,
}

impl AgentRegistry {
    #[must_use]
    pub fn new(default_async_minutes: u32) -> Self {
        Self { cards: RwLock::new(BTreeMap::new()), default_async: default_async_minutes.clamp(1, ASYNC_MAX_MINUTES) }
    }

    #[must_use]
    pub fn default_async_minutes(&self) -> u32 {
        self.default_async
    }

    /// Replaces the card of `card.agent`.
    ///
    /// # Errors
    /// A capability id another agent already registered, or one outside the card's agent.
    pub fn register(&self, card: AgentCard) -> MeshResult<()> {
        let mut cards = self.cards.write().map_err(|_| AgentMeshError::Invalid("registry lock poisoned".into()))?;
        for cap in &card.capabilities {
            if cap.agent() != card.agent {
                return Err(AgentMeshError::Invalid(format!("Capability {} does not belong to agent {}", cap.id, card.agent)));
            }
            let taken = cards.values().any(|c| c.agent != card.agent && c.capabilities.iter().any(|o| o.id == cap.id));
            if taken {
                return Err(AgentMeshError::Invalid(format!("Capability {} is already registered.", cap.id)));
            }
        }
        cards.insert(card.agent.clone(), card);
        Ok(())
    }

    #[must_use]
    pub fn cards(&self) -> Vec<AgentCard> {
        self.cards.read().map(|c| c.values().cloned().collect()).unwrap_or_default()
    }

    #[must_use]
    pub fn capability(&self, id: &str) -> Option<Capability> {
        let cards = self.cards.read().ok()?;
        cards.values().flat_map(|c| c.capabilities.iter()).find(|c| c.id == id).cloned()
    }

    /// Stable over what peers see; changes whenever an announcement is due.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let announced: Vec<Value> = self.cards().iter().map(|c| c.announced(self.default_async)).collect();
        hex::encode(Sha256::digest(Value::Array(announced).to_string().as_bytes()))
    }

    /// Runs a capability on this node; the peer path calls this only after the policy allowed it.
    /// `AnswererUnavailable` propagates so the caller keeps the request queued.
    ///
    /// # Errors
    /// `Err(())` only for `AnswererUnavailable`; a reused owner corr id is `Invalid` inside `Ok(Err)`.
    pub async fn invoke(
        &self,
        pool: &DbPool,
        capability_id: &str,
        args: Map<String, Value>,
        caller: Caller,
        corr_id: Option<&str>,
        question: Option<String>,
    ) -> MeshResult<Result<AgentResult, HandlerUnavailable>> {
        if let Some(id) = corr_id
            && caller.is_owner()
        {
            let used = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM agent_local_calls WHERE corr_id = ?")
                .bind(id)
                .fetch_one(pool.inner())
                .await?;
            if used > 0 {
                return Err(AgentMeshError::Invalid("That corr_id was already used for a local call.".into()));
            }
        }
        let corr_id = corr_id.map_or_else(crate::support::uuid, str::to_string);
        let Some(capability) = self.capability(capability_id).filter(|c| !c.owner_only || caller.is_owner()) else {
            return Ok(Ok(AgentResult::unavailable(&corr_id)));
        };

        let owner = caller.is_owner();
        let call = AgentCall { capability: capability_id.to_string(), args, caller, corr_id: corr_id.clone(), question };
        let out = match (capability.handler)(call).await {
            Ok(out) => out,
            Err(HandlerError::AnswererUnavailable) => return Ok(Err(HandlerUnavailable)),
            Err(HandlerError::AnswerFailed { reason, cost }) => {
                let fields = json!({ "summary": "The answer could not be completed.", "final": true, "cost": cost });
                let status = if reason.is_some() { "denied" } else { "failed" };
                return Ok(Ok(AgentResult::new(status, &corr_id, fields.as_object().cloned(), reason)));
            }
            Err(HandlerError::Failed(error)) => {
                tracing::warn!(capability = capability_id, %error, "agent capability failed");
                return Ok(Ok(AgentResult::new("failed", &corr_id, summary("The capability failed."), None)));
            }
        };

        let done = if capability.mode == Mode::Action { "done" } else { "answered" };
        let result = match out {
            HandlerOutput::Result(r) => AgentResult { corr_id: corr_id.clone(), ..r },
            HandlerOutput::Fields(fields) => AgentResult::new(done, &corr_id, Some(fields), None),
            HandlerOutput::Text(text) => AgentResult::new(done, &corr_id, json!({ "text": text }).as_object().cloned(), None),
        };
        if result.status == "pending" && capability.mode == Mode::Read {
            return Ok(Ok(AgentResult::new("failed", &corr_id, summary("A read capability cannot answer later."), None)));
        }
        if result.status == "pending" && owner {
            sqlx::query(
                "INSERT OR IGNORE INTO agent_local_calls (corr_id, capability, created_at, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(&corr_id)
            .bind(capability_id)
            .bind(db_now())
            .bind(db_now())
            .execute(pool.inner())
            .await?;
        }
        Ok(Ok(result))
    }

    /// Claims an owner-side call that returned `pending` once; false when it is not an open local call.
    ///
    /// # Errors
    /// Database failures.
    pub async fn complete_local(&self, pool: &DbPool, corr_id: &str, capability: &str, result: &AgentResult) -> MeshResult<bool> {
        if !result.is_final() {
            return Ok(false);
        }
        let claimed = sqlx::query(
            "UPDATE agent_local_calls SET completed_at = ?, updated_at = ? WHERE corr_id = ? AND capability = ? AND completed_at IS NULL",
        )
        .bind(db_now())
        .bind(db_now())
        .bind(corr_id)
        .bind(capability)
        .execute(pool.inner())
        .await?;
        Ok(claimed.rows_affected() == 1)
    }

    /// Ends owner-side calls pending past their capability's async limit as `failed` / `expired`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn expire_local(&self, pool: &DbPool) -> MeshResult<usize> {
        let minute_ago = db_time(chrono::Utc::now() - chrono::Duration::minutes(1));
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT corr_id, capability, created_at FROM agent_local_calls WHERE completed_at IS NULL AND created_at < ?",
        )
        .bind(minute_ago)
        .fetch_all(pool.inner())
        .await?;
        let mut count = 0;
        for (corr_id, capability, created_at) in rows {
            let minutes = self.capability(&capability).map_or(self.default_async, |c| c.async_minutes(self.default_async));
            let created = parse_db_time(&created_at).unwrap_or_else(chrono::Utc::now);
            if created >= chrono::Utc::now() - chrono::Duration::minutes(i64::from(minutes)) {
                continue;
            }
            let expired = AgentResult::new("failed", &corr_id, summary("The action expired."), Some(RefusalReason::Expired));
            if self.complete_local(pool, &corr_id, &capability, &expired).await? {
                count += 1;
            }
        }
        Ok(count)
    }
}

/// The handler had no answerer (model daemon) right now; the request stays queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandlerUnavailable;

fn summary(text: &str) -> Option<Map<String, Value>> {
    json!({ "summary": text }).as_object().cloned()
}
