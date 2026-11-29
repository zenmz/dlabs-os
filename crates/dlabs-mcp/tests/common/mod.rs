#![allow(dead_code, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dlabs_mcp::{
    ActivityFilter, Advanced, BackendResult, ChatScope, CoreBackend, Delegation, InstalledPackages, NewArtifact,
    NewTask, NewWorkflow, TaskChanges, TaskPage, TaskQuery, ToolContext, WorkflowKey, WorkflowPage,
};
use serde_json::{json, Value};

/// Settings, chat taint, tasks, and peer agents in memory; the rest of the core is out of these tests' reach.
#[derive(Default)]
pub struct FakeBackend {
    pub settings: Mutex<HashMap<String, Value>>,
    /// Session id => holds member data.
    pub sessions: Mutex<HashMap<String, bool>>,
    /// Session id => the project the chat is bound to.
    pub scopes: Mutex<HashMap<String, Value>>,
    pub tasks: Mutex<Vec<Value>>,
    pub peer_agents: Mutex<Vec<Value>>,
    pub delegations: Mutex<Vec<(i64, String)>>,
}

fn unavailable<T>() -> BackendResult<T> {
    Err("not available in this test".to_string())
}

impl FakeBackend {
    pub fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn with_session(self: &Arc<Self>, session: &str, peer_data: bool) -> Arc<Self> {
        self.sessions.lock().unwrap().insert(session.to_string(), peer_data);
        Arc::clone(self)
    }

    pub fn session_marked(&self, session: &str) -> bool {
        self.sessions.lock().unwrap().get(session).copied().unwrap_or(false)
    }

    pub async fn create_task_row(&self, title: &str) {
        self.create_task(NewTask { title: title.to_string(), ..NewTask::default() }).await.unwrap();
    }
}

pub fn untracked(backend: &Arc<FakeBackend>) -> ToolContext {
    ToolContext::new(backend.clone(), ChatScope::untracked())
}

pub fn chat(backend: &Arc<FakeBackend>, session: &str, tainted: bool) -> ToolContext {
    ToolContext::new(backend.clone(), ChatScope { session: Some(session.to_string()), tainted, scope: None })
}

#[async_trait]
impl CoreBackend for FakeBackend {
    async fn setting(&self, key: &str) -> Option<Value> {
        self.settings.lock().unwrap().get(key).cloned()
    }

    async fn put_setting(&self, key: &str, value: &Value) -> BackendResult<()> {
        self.settings.lock().unwrap().insert(key.to_string(), value.clone());
        Ok(())
    }

    async fn installed_packages(&self) -> InstalledPackages {
        InstalledPackages {
            plugins: vec![
                json!({ "slug": "dsystem", "name": "DSystem", "description": "System" }),
                json!({ "slug": "dchat", "name": "DChat", "description": "Chat" }),
            ],
            widgets: vec![
                json!({ "slug": "ai-chat", "surfaces": [{ "id": "panel", "kind": "overlay", "grid": { "colSpan": 8, "rowSpan": 6 } }] }),
                json!({ "slug": "metrics", "surfaces": [{ "id": "cpu", "kind": "rail", "title": "CPU", "order": 2, "grid": { "colSpan": 6, "rowSpan": 2 } }] }),
            ],
        }
    }

    async fn projects(&self) -> BackendResult<Vec<Value>> {
        Ok(vec![json!({ "name": "Shop", "path": "/srv/shop" })])
    }

    async fn p2p_ca_status(&self) -> BackendResult<Value> {
        Ok(json!({ "founder": true }))
    }

    async fn p2p_mailbox_diagnostics(&self) -> BackendResult<Value> {
        unavailable()
    }

    async fn p2p_peer_agents(&self) -> BackendResult<Vec<Value>> {
        Ok(self.peer_agents.lock().unwrap().clone())
    }

    async fn p2p_create_pairing(&self, _label: Option<String>) -> BackendResult<Value> {
        unavailable()
    }

    async fn p2p_join_pairing(&self, _pin_or_token: &str, _device_name: &str) -> BackendResult<Value> {
        unavailable()
    }

    async fn daemons_status(&self) -> BackendResult<Value> {
        unavailable()
    }

    async fn restart_daemon(&self, _slug: &str, _reason: &str) -> BackendResult<Value> {
        unavailable()
    }

    async fn dsystem_items(&self) -> BackendResult<Value> {
        unavailable()
    }

    async fn dsystem_uninstall(&self, _kind: &str, _slug: &str, _purge: bool) -> BackendResult<Value> {
        unavailable()
    }

    async fn create_task(&self, task: NewTask) -> BackendResult<Value> {
        let mut tasks = self.tasks.lock().unwrap();
        let row = json!({
            "id": tasks.len() as i64 + 1,
            "title": task.title,
            "status": "todo",
            "priority": task.priority,
            "due_date": task.due_date,
            "metadata": task.metadata,
            "created_at": "2026-11-26 10:00:00",
        });
        tasks.push(row.clone());
        Ok(row)
    }

    async fn list_tasks(&self, query: TaskQuery) -> BackendResult<TaskPage> {
        let tasks = self.tasks.lock().unwrap();
        Ok(TaskPage {
            tasks: tasks.iter().take(query.limit).cloned().collect(),
            summary: json!({ "total": tasks.len() }),
        })
    }

    async fn find_task(&self, id: i64) -> BackendResult<Option<Value>> {
        Ok(self.tasks.lock().unwrap().iter().find(|t| t["id"] == id).cloned())
    }

    async fn update_task(&self, _id: i64, _changes: TaskChanges) -> BackendResult<Value> {
        unavailable()
    }

    async fn delegate_task(&self, id: i64, peer: &str, _instructions: Option<&str>) -> BackendResult<Delegation> {
        self.delegations.lock().unwrap().push((id, peer.to_string()));
        Ok(Delegation { handover_id: "h-1".into(), recipient_endpoint_id: peer.to_string() })
    }

    async fn create_workflow(&self, _workflow: NewWorkflow, _peer_data: bool) -> BackendResult<Value> {
        unavailable()
    }

    async fn list_workflows(&self, _status: Option<&str>) -> BackendResult<WorkflowPage> {
        unavailable()
    }

    async fn find_workflow(&self, _key: WorkflowKey) -> BackendResult<Option<Value>> {
        Ok(None)
    }

    async fn advance_workflow(&self, _id: i64, _step_result: Value, _peer_data: bool) -> BackendResult<Advanced> {
        unavailable()
    }

    async fn store_artifact(&self, _artifact: NewArtifact) -> BackendResult<Value> {
        unavailable()
    }

    async fn list_artifacts(&self, _workflow_id: i64) -> BackendResult<Vec<Value>> {
        unavailable()
    }

    async fn find_artifact(&self, _uuid_or_hash: &str) -> BackendResult<Option<Value>> {
        Ok(None)
    }

    async fn preview_artifact(&self, _artifact_uuid: &str, _max_chars: usize) -> BackendResult<Value> {
        unavailable()
    }

    async fn activities(&self, _filter: ActivityFilter) -> BackendResult<Vec<Value>> {
        Ok(vec![json!({
            "uuid": "a-1", "activity_type": "task_created", "entity_type": "task", "entity_uuid": "t-1",
            "actor_type": "agent", "actor_name": "AI Assistant", "summary": "Created", "severity": "info",
            "created_at": "2026-11-26 10:00:00",
        })])
    }

    async fn session_peer_data(&self, session: &str) -> Option<bool> {
        self.sessions.lock().unwrap().get(session).copied()
    }

    async fn session_scope(&self, session: &str) -> Option<Value> {
        self.scopes.lock().unwrap().get(session).cloned()
    }

    async fn mark_session_peer_data(&self, session: &str) {
        self.sessions.lock().unwrap().insert(session.to_string(), true);
    }
}

impl FakeBackend {
    pub fn with_scope(self: &Arc<Self>, session: &str, scope: Value) -> Arc<Self> {
        self.scopes.lock().unwrap().insert(session.to_string(), scope);
        Arc::clone(self)
    }
}
