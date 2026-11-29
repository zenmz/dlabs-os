//! Core state the MCP tools read and change; implemented by the HTTP core over its database, P2P node, and packages.

use async_trait::async_trait;
use serde_json::{Map, Value};

pub type BackendResult<T> = Result<T, String>;

/// `p2p_join_pairing` error when this node has no P2P endpoint; shown as is.
pub const P2P_UNAVAILABLE: &str = "The local P2P daemon is not running or cannot be reached.";

/// Manifests of the installed packages (each with at least `slug`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InstalledPackages {
    pub plugins: Vec<Value>,
    pub widgets: Vec<Value>,
}

impl InstalledPackages {
    pub fn slugs(manifests: &[Value]) -> Vec<String> {
        manifests.iter().filter_map(|m| m.get("slug").and_then(Value::as_str).map(str::to_string)).collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewTask {
    pub title: String,
    pub description: Option<String>,
    pub priority: String,
    /// `YYYY-MM-DD`.
    pub due_date: Option<String>,
    pub tags: Option<Vec<Value>>,
    pub metadata: Map<String, Value>,
}

#[derive(Debug, Clone, Default)]
pub struct TaskQuery {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub limit: usize,
}

/// Tasks ordered open first, then by due date, then newest; `summary` holds `total`, `todo`, `in_progress`, `done`.
#[derive(Debug, Clone, Default)]
pub struct TaskPage {
    pub tasks: Vec<Value>,
    pub summary: Value,
}

/// Columns to change; `completed_at` follows `status` (set on the first `done`, cleared otherwise).
#[derive(Debug, Clone, Default)]
pub struct TaskChanges {
    pub title: Option<String>,
    /// `Some(None)` clears the description.
    pub description: Option<Option<String>>,
    pub priority: Option<String>,
    pub status: Option<String>,
    /// Stamps `metadata.p2p_peer_data` (written from a chat that holds member data).
    pub peer_data: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegation {
    pub handover_id: String,
    pub recipient_endpoint_id: String,
}

#[derive(Debug, Clone, Default)]
pub struct NewWorkflow {
    pub title: String,
    pub description: Option<String>,
    /// Role => trusted contact (endpoint id or exact name).
    pub assignees: Map<String, Value>,
    pub initial_context: Map<String, Value>,
    pub created_by: String,
}

/// Newest first, at most 50; `summary` holds `total`, `active`, `completed`.
#[derive(Debug, Clone, Default)]
pub struct WorkflowPage {
    pub workflows: Vec<Value>,
    pub summary: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowKey {
    Uuid(String),
    Id(i64),
}

#[derive(Debug, Clone)]
pub struct Advanced {
    pub workflow: Value,
    pub delegation: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct NewArtifact {
    pub workflow_uuid: String,
    pub name: String,
    pub content: String,
    pub mime_type: Option<String>,
    pub step_id: Option<String>,
    pub task_id: Option<i64>,
    pub creator_name: String,
    pub peer_data: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ActivityFilter {
    pub entity_type: Option<String>,
    pub entity_uuid: Option<String>,
    pub actor_type: Option<String>,
    pub severity: Option<String>,
    pub limit: usize,
}

/// Row shapes: a task is its `workspace_tasks` row (JSON columns decoded); a workflow is
/// `{id, uuid, title, description, status, current_step_index, steps, context, created_by, created_at}`;
/// an artifact is its row plus `formatted_size` and `is_textual`; an activity is its `workspace_activities` row.
#[async_trait]
pub trait CoreBackend: Send + Sync {
    /// Decoded value of a core setting.
    async fn setting(&self, key: &str) -> Option<Value>;
    async fn put_setting(&self, key: &str, value: &Value) -> BackendResult<()>;
    async fn installed_packages(&self) -> InstalledPackages;
    /// Core projects by name, at most 50: `name`, `path`, and `domain` when one is known.
    async fn projects(&self) -> BackendResult<Vec<Value>>;

    async fn p2p_ca_status(&self) -> BackendResult<Value>;
    async fn p2p_mailbox_diagnostics(&self) -> BackendResult<Value>;
    async fn p2p_peer_agents(&self) -> BackendResult<Vec<Value>>;
    /// The new pairing session (`token`, `pin`, `qr_payload`, `expires_in`, `host`).
    async fn p2p_create_pairing(&self, label: Option<String>) -> BackendResult<Value>;
    /// The joined pairing session (`status`, `token`, `host`).
    async fn p2p_join_pairing(&self, pin_or_token: &str, device_name: &str) -> BackendResult<Value>;

    /// Supervisor view: `daemons` entries carry `is_running` and `is_failed`.
    async fn daemons_status(&self) -> BackendResult<Value>;
    async fn restart_daemon(&self, slug: &str, reason: &str) -> BackendResult<Value>;

    /// DSystem inventory: `{plugins, widgets, self}` rows with `type`, `slug`, `removable`, `hasMigrations`.
    async fn dsystem_items(&self) -> BackendResult<Value>;
    /// Removes an installed, removable package; `purge` also drops its data.
    async fn dsystem_uninstall(&self, kind: &str, slug: &str, purge: bool) -> BackendResult<Value>;

    async fn create_task(&self, task: NewTask) -> BackendResult<Value>;
    async fn list_tasks(&self, query: TaskQuery) -> BackendResult<TaskPage>;
    async fn find_task(&self, id: i64) -> BackendResult<Option<Value>>;
    async fn update_task(&self, id: i64, changes: TaskChanges) -> BackendResult<Value>;
    async fn delegate_task(&self, id: i64, peer: &str, instructions: Option<&str>) -> BackendResult<Delegation>;

    /// Creates the workflow and hands its first step to its assignee.
    async fn create_workflow(&self, workflow: NewWorkflow, peer_data: bool) -> BackendResult<Value>;
    async fn list_workflows(&self, status: Option<&str>) -> BackendResult<WorkflowPage>;
    async fn find_workflow(&self, key: WorkflowKey) -> BackendResult<Option<Value>>;
    /// Completes the active step with `step_result`, closes its task, and routes the next step.
    async fn advance_workflow(&self, id: i64, step_result: Value, peer_data: bool) -> BackendResult<Advanced>;

    async fn store_artifact(&self, artifact: NewArtifact) -> BackendResult<Value>;
    /// Newest first.
    async fn list_artifacts(&self, workflow_id: i64) -> BackendResult<Vec<Value>>;
    async fn find_artifact(&self, uuid_or_hash: &str) -> BackendResult<Option<Value>>;
    /// Preview with up to `max_chars` of textual content (`content`, `truncated`, `total_chars`).
    async fn preview_artifact(&self, artifact_uuid: &str, max_chars: usize) -> BackendResult<Value>;

    /// Newest first.
    async fn activities(&self, filter: ActivityFilter) -> BackendResult<Vec<Value>>;

    /// Whether an assistant chat holds member data; `None` for an unknown chat.
    async fn session_peer_data(&self, session: &str) -> Option<bool>;
    async fn mark_session_peer_data(&self, session: &str);

    /// The project a chat is bound to (`{provider, ref, label}`); `None` for a chat without one (the overlay).
    async fn session_scope(&self, session: &str) -> Option<Value> {
        let _ = session;
        None
    }
}
