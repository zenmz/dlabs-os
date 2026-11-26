//! Agent mesh: per-project rosters, the inbound policy, peer requests and approvals, threads, tasks between peers,
//! presence and schedule sources. State lives in the core SQLite database; traffic goes through the embedded P2P node.

pub mod answering;
pub mod approvals;
pub mod audit;
pub mod cards;
pub mod client;
pub mod error;
pub mod frames;
pub mod inbound;
pub mod limits;
pub mod node;
pub mod policy;
pub mod presence;
pub mod project_ref;
pub mod refusal_reason;
pub mod registry;
pub mod roster;
pub mod schedule;
pub mod support;
pub mod sweeper;
pub mod tasks;
pub mod threads;

pub use answering::{SCOPED_TOKEN_TTL_MINUTES, ScopedCall, untrusted_line};
pub use audit::{AuditCompletion, AuditEntry};
pub use error::{AgentMeshError, MeshResult};
pub use limits::{MeshRateLimits, PolicyGates, validate_audit_items, validate_date_range};
pub use node::MeshNode;
pub use policy::{PolicyDecision, PolicyRequest};
pub use project_ref::ProjectRef;
pub use refusal_reason::RefusalReason;
pub use registry::{AgentCall, AgentCard, AgentRegistry, AgentResult, Caller, Capability, HandlerError, HandlerOutput, Mode, ScopedToolSpec};
pub use schedule::ScheduleSources;

use dlabs_db::DbPool;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Instant;

/// Refusal code for a legacy (`dagent`) handover from a sender, `None` to accept.
pub type LegacyGate = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Upstream `config/agent_mesh.php`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshConfig {
    /// Off until rosters are published; legacy agent traffic is ungated while off.
    pub enabled: bool,
    /// A long-running action that does not complete within this many minutes ends as `failed`.
    pub async_max_minutes: u32,
}

impl Default for MeshConfig {
    fn default() -> Self {
        Self { enabled: false, async_max_minutes: registry::DEFAULT_ASYNC_MINUTES }
    }
}

impl MeshConfig {
    /// `AGENT_MESH_ENABLED` and `AGENT_MESH_ASYNC_MAX_MINUTES`, as upstream reads them.
    #[must_use]
    pub fn from_env() -> Self {
        let enabled = std::env::var("AGENT_MESH_ENABLED").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"));
        let async_max_minutes = std::env::var("AGENT_MESH_ASYNC_MAX_MINUTES")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(registry::DEFAULT_ASYNC_MINUTES);
        Self { enabled, async_max_minutes }
    }
}

/// The mesh on this node; one per process, shared behind an `Arc`.
pub struct AgentMesh {
    pool: DbPool,
    node: Arc<dyn MeshNode>,
    enabled: AtomicBool,
    pub limits: MeshRateLimits,
    pub gates: PolicyGates,
    pub registry: AgentRegistry,
    pub schedule: ScheduleSources,
    roster_cache: RwLock<HashMap<String, Vec<String>>>,
    blocked_cache: RwLock<HashSet<String>>,
    roster_lock: tokio::sync::Mutex<()>,
    thread_lock: tokio::sync::Mutex<()>,
    task_lock: tokio::sync::Mutex<()>,
    outbound_lock: tokio::sync::Mutex<()>,
    legacy_replies: Mutex<HashMap<String, (String, Instant)>>,
    legacy_notify: tokio::sync::Notify,
    answerer: RwLock<Option<Arc<dyn answering::IsolatedAnswerer>>>,
    scoped_mcp_url: RwLock<Option<String>>,
    encrypter: RwLock<Arc<dlabs_crypt::Encrypter>>,
    availability: RwLock<Option<Arc<dyn answering::AvailabilitySource>>>,
    materials: RwLock<HashMap<String, (answering::MaterialsResolver, bool)>>,
    task_handlers: RwLock<HashMap<String, Arc<dyn tasks::TaskKindHandler>>>,
}

impl std::fmt::Debug for AgentMesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentMesh").field("enabled", &self.enabled()).finish_non_exhaustive()
    }
}

impl AgentMesh {
    /// Builds the mesh on the core database and P2P node: caches, the `core` agent card (`core.presence`), and the
    /// `core.tasks` schedule source.
    ///
    /// # Errors
    /// Database failures while loading the caches.
    pub async fn boot(pool: DbPool, node: Arc<dyn MeshNode>, config: MeshConfig) -> MeshResult<Arc<Self>> {
        let encrypter = Arc::new(answering::ephemeral_encrypter());
        let mesh = Arc::new_cyclic(|weak: &Weak<Self>| {
            let mesh = Self {
                pool: pool.clone(),
                node,
                enabled: AtomicBool::new(config.enabled),
                limits: MeshRateLimits::default(),
                gates: PolicyGates::default(),
                registry: AgentRegistry::new(config.async_max_minutes),
                schedule: ScheduleSources::default(),
                roster_cache: RwLock::new(HashMap::new()),
                blocked_cache: RwLock::new(HashSet::new()),
                roster_lock: tokio::sync::Mutex::new(()),
                thread_lock: tokio::sync::Mutex::new(()),
                task_lock: tokio::sync::Mutex::new(()),
                outbound_lock: tokio::sync::Mutex::new(()),
                legacy_replies: Mutex::new(HashMap::new()),
                legacy_notify: tokio::sync::Notify::new(),
                answerer: RwLock::new(None),
                scoped_mcp_url: RwLock::new(None),
                encrypter: RwLock::new(encrypter),
                availability: RwLock::new(None),
                materials: RwLock::new(HashMap::new()),
                task_handlers: RwLock::new(HashMap::new()),
            };
            mesh.gates.install_default_gates();
            mesh.register_core(weak.clone(), pool);
            mesh
        });
        mesh.reload_roster_cache().await?;
        mesh.reload_blocked_cache().await?;
        Ok(mesh)
    }

    fn register_core(&self, weak: Weak<Self>, pool: DbPool) {
        let presence: registry::CapabilityHandler = Arc::new(move |_call| {
            let weak = weak.clone();
            Box::pin(async move {
                let mesh = weak.upgrade().ok_or_else(|| HandlerError::Failed("mesh stopped".into()))?;
                let state = mesh.presence_current().await.map_err(|e| HandlerError::Failed(e.to_string()))?;
                let fields = json!({ "text": state, "data": { "presence": state } });
                Ok(HandlerOutput::Fields(fields.as_object().cloned().unwrap_or_default()))
            })
        });
        let described = "Presence of this node owner: online, away, busy, or focus.";
        if let Ok(capability) = Capability::new("core.presence", Mode::Read, false, described, presence)
            && let Err(error) = self.registry.register(AgentCard::new("core", "Core", vec![capability]))
        {
            tracing::warn!(%error, "agent mesh: core card not registered");
        }

        let tasks: schedule::ScheduleSourceFn = Arc::new(move |from: String, to: String| {
            let pool = pool.clone();
            Box::pin(async move {
                let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
                    "SELECT id, title, date(due_date), status FROM workspace_tasks WHERE due_date IS NOT NULL
                     AND date(due_date) BETWEEN ? AND ? ORDER BY due_date LIMIT ?",
                )
                .bind(from.chars().take(10).collect::<String>())
                .bind(to.chars().take(10).collect::<String>())
                .bind(schedule::ITEMS_MAX as i64)
                .fetch_all(pool.inner())
                .await
                .map_err(|e| e.to_string())?;
                Ok(rows
                    .into_iter()
                    .map(|(id, title, due, status)| {
                        json!({
                            "ref": format!("workspace-task:{id}"), "title": title, "all_day": true, "due_date": due,
                            "status": status, "open_intent": { "slug": "core.tasks", "args": { "task": id } },
                        })
                    })
                    .collect::<Vec<Value>>())
            })
        });
        if let Err(error) = self.schedule.register("core.tasks", "Tasks", tasks) {
            tracing::warn!(%error, "agent mesh: core.tasks source not registered");
        }
    }

    #[must_use]
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    #[must_use]
    pub fn node(&self) -> &Arc<dyn MeshNode> {
        &self.node
    }

    /// This node's endpoint id; empty when the P2P node is not running.
    #[must_use]
    pub fn self_id(&self) -> String {
        self.node.endpoint_id()
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// The legacy handover gate: a refusal code for `sender`, audited like upstream (`legacy_handover`, `rejected`).
    #[must_use]
    pub fn handover_gate(self: &Arc<Self>) -> LegacyGate {
        let weak = Arc::downgrade(self);
        Arc::new(move |sender: &str| {
            let mesh = weak.upgrade()?;
            let reason = mesh.decide_legacy(sender)?;
            let entry = AuditEntry { reason: Some(reason.as_str().to_string()), ..AuditEntry::new(sender, "legacy_handover", "rejected") };
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    if let Err(error) = mesh.audit_refusal(entry).await {
                        tracing::warn!(%error, "agent mesh: legacy handover refusal not audited");
                    }
                });
            }
            Some(reason.as_str().to_string())
        })
    }
}
