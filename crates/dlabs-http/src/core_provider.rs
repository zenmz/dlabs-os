//! Host side of the guest `core` hostcalls: shared mesh projects and core workspace tasks.

use crate::router::AppState;
use crate::workspace::tasks::{find_task_row, update_task};
use async_trait::async_trait;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use dlabs_agent_mesh::ProjectRef;
use dlabs_plugin_host::capabilities::core::{CoreProvider, ProjectInfo, TaskInfo};
use serde_json::{Value, json};
use sqlx::Row;

/// A project id is the canonical `{creator, provider, uid}` JSON of its mesh reference.
pub fn project_id(project: &ProjectRef) -> String {
    project.to_value().to_string()
}

#[derive(Debug, Clone)]
pub struct HostCore {
    state: AppState,
}

impl HostCore {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

/// `(platform namespace, machine id)` from the KeyVault resolver, the value an envelope binds to.
fn machine_identity() -> Result<(String, String), String> {
    let adapter = dlabs_keyvault::MachineIdResolver::detect();
    let id = adapter.current().map_err(|e| e.to_string())?;
    Ok((adapter.platform_namespace().to_string(), id.trim().to_string()))
}

#[async_trait]
impl CoreProvider for HostCore {
    async fn machine_id(&self) -> Result<(String, String), String> {
        machine_identity()
    }

    fn agent_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.state.config.ports.ai_chat)
    }

    /// The switch the owner flips in AI settings; unreadable counts as off.
    fn ai_enabled(&self) -> bool {
        self.state
            .ai_config_service()
            .get()
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }
    /// The rosters this node is a member of (empty when the mesh is not set up), with the owner-confirmed checkout path.
    async fn get_projects(&self) -> Vec<ProjectInfo> {
        let Some(mesh) = &self.state.agent_mesh else { return Vec::new() };
        let me = mesh.self_id();
        if me.is_empty() {
            return Vec::new();
        }
        let Ok(rosters) = mesh.rosters().await else { return Vec::new() };
        let mut projects = Vec::new();
        for roster in rosters.into_iter().filter(|r| r.member_ids().contains(&me)) {
            let created_at: Option<String> = sqlx::query_scalar("SELECT created_at FROM agent_rosters WHERE project_key = ?")
                .bind(roster.project.key())
                .fetch_optional(mesh.pool().inner())
                .await
                .ok()
                .flatten()
                .flatten();
            projects.push(ProjectInfo {
                id: project_id(&roster.project),
                path: mesh.repo_bound(&roster.project).await.ok().flatten().unwrap_or_default(),
                name: roster.title,
                created_at: created_at.unwrap_or_default(),
            });
        }
        projects
    }

    async fn get_task(&self, task_id: &str) -> Option<TaskInfo> {
        let pool = self.state.pool().await?;
        let row = find_task_row(&pool, task_id).await?;
        let id: i64 = row.try_get("id").ok()?;
        // A core task taken from a peer keeps its mesh project on the inbox row that holds it.
        let project_ref: Option<String> =
            sqlx::query_scalar("SELECT project_ref FROM agent_task_inbox WHERE handler = 'core' AND local_ref = ? LIMIT 1")
                .bind(id.to_string())
                .fetch_optional(pool.inner())
                .await
                .ok()
                .flatten();
        Some(TaskInfo {
            id: id.to_string(),
            title: row.try_get("title").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            project_id: project_ref
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .and_then(|v| ProjectRef::try_from_value(&v))
                .map(|p| project_id(&p)),
        })
    }

    /// Same path as `PUT /api/workspace/tasks/{id}`: validation, activity log, workflow relay and mesh status report.
    async fn update_task(&self, task_id: &str, status: &str) -> Result<(), String> {
        let response = update_task(State(self.state.clone()), Path(task_id.to_string()), Json(json!({ "status": status }))).await;
        match response.status() {
            s if s.is_success() => Ok(()),
            StatusCode::NOT_FOUND => Err(format!("task-not-found: {task_id}")),
            s => {
                let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap_or_default();
                let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                Err(body["message"].as_str().map_or_else(|| format!("update-task-failed: {s}"), str::to_string))
            }
        }
    }
}
