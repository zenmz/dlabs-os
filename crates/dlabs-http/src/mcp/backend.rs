//! `dlabs_mcp::CoreBackend` over the core database, the P2P node, and the loaded packages.

use crate::p2p_routes;
use crate::router::AppState;
use crate::workspace::activities::{count_matching, log_activity};
use crate::workspace::artifacts::{self, formatted_size, get_blob_path, is_diff, is_image, is_json, is_markdown, is_textual};
use crate::workspace::iso_now;
use crate::workspace::tasks::{find_task_row, row_to_task_json};
use crate::workspace::workflow_relay::{self, DAGENT_APP};
use crate::workspace::workflows::mark_step_advanced;
use crate::workspace::system;
use async_trait::async_trait;
use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use dlabs_db::DbPool;
use dlabs_mcp::{
    ActivityFilter, Advanced, BackendResult, CoreBackend, Delegation, InstalledPackages, NewArtifact, NewTask,
    NewWorkflow, TaskChanges, TaskPage, TaskQuery, WorkflowKey, WorkflowPage,
};
use serde_json::{Map, Value, json};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

const AI_CHAT: &str = "ai-chat";

#[derive(Debug)]
pub struct CoreMcpBackend {
    state: AppState,
}

impl CoreMcpBackend {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    async fn pool(&self) -> BackendResult<DbPool> {
        self.state.pool().await.ok_or_else(|| "Database unavailable".to_string())
    }

    async fn ai_chat(&self, method: Method, session: &str, action: &str) -> Option<(StatusCode, Value)> {
        let manager = self.state.plugin_manager.as_ref()?;
        manager.get_package(AI_CHAT).await?;
        let uri = format!("/api/ai-chat/{}/{action}", encode_segment(session));
        let req = Request::builder().method(method).uri(uri).body(Body::empty()).ok()?;
        Some(decode(manager.dispatch_http(AI_CHAT, req).await).await)
    }

    async fn workflow_row(&self, pool: &DbPool, id: i64) -> BackendResult<Value> {
        sqlx::query("SELECT * FROM workspace_workflows WHERE id = ?")
            .bind(id)
            .fetch_optional(pool.inner())
            .await
            .map_err(|e| e.to_string())?
            .map(|row| workflow_json(&row))
            .ok_or_else(|| format!("Workflow with ID {id} not found."))
    }
}

async fn decode(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap_or_default();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn error_message(status: StatusCode, body: &Value) -> String {
    ["message", "error"]
        .iter()
        .find_map(|k| body.get(*k).and_then(Value::as_str))
        .map(str::to_string)
        .unwrap_or_else(|| format!("Request failed with status {status}."))
}

async fn ok_body(response: Response) -> BackendResult<Value> {
    let (status, body) = decode(response).await;
    if status.is_success() { Ok(body) } else { Err(error_message(status, &body)) }
}

fn encode_segment(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn json_column(row: &SqliteRow, column: &str) -> Option<Value> {
    row.try_get::<Option<String>, _>(column)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn workflow_json(row: &SqliteRow) -> Value {
    json!({
        "id": row.try_get::<i64, _>("id").unwrap_or(0),
        "uuid": row.try_get::<String, _>("uuid").unwrap_or_default(),
        "title": row.try_get::<String, _>("title").unwrap_or_default(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "status": row.try_get::<String, _>("status").unwrap_or_default(),
        "current_step_index": row.try_get::<i64, _>("current_step_index").unwrap_or(0),
        "steps": json_column(row, "steps").unwrap_or_else(|| json!([])),
        "context": json_column(row, "context").unwrap_or_else(|| json!({})),
        "created_by": row.try_get::<Option<String>, _>("created_by").ok().flatten(),
        "created_at": row.try_get::<Option<String>, _>("created_at").ok().flatten(),
    })
}

fn artifact_json(row: &SqliteRow) -> Value {
    let name: String = row.try_get("name").unwrap_or_default();
    let mime: String = row.try_get("mime_type").unwrap_or_else(|_| "text/plain".to_string());
    let size: i64 = row.try_get("size_bytes").unwrap_or(0);
    json!({
        "id": row.try_get::<i64, _>("id").unwrap_or(0),
        "uuid": row.try_get::<String, _>("uuid").unwrap_or_default(),
        "workflow_id": row.try_get::<Option<i64>, _>("workflow_id").ok().flatten(),
        "workflow_step_id": row.try_get::<Option<String>, _>("workflow_step_id").ok().flatten(),
        "task_id": row.try_get::<Option<i64>, _>("task_id").ok().flatten(),
        "name": name,
        "hash": row.try_get::<String, _>("hash").unwrap_or_default(),
        "mime_type": mime,
        "size_bytes": size,
        "creator_type": row.try_get::<Option<String>, _>("creator_type").ok().flatten(),
        "creator_name": row.try_get::<Option<String>, _>("creator_name").ok().flatten(),
        "metadata": json_column(row, "metadata").unwrap_or(Value::Null),
        "created_at": row.try_get::<Option<String>, _>("created_at").ok().flatten(),
        "updated_at": row.try_get::<Option<String>, _>("updated_at").ok().flatten(),
        "formatted_size": formatted_size(size),
        "is_textual": is_textual(&mime, &name),
    })
}

fn activity_json(row: &SqliteRow) -> Value {
    json!({
        "id": row.try_get::<i64, _>("id").unwrap_or(0),
        "uuid": row.try_get::<String, _>("uuid").unwrap_or_default(),
        "activity_type": row.try_get::<String, _>("activity_type").unwrap_or_default(),
        "entity_type": row.try_get::<String, _>("entity_type").unwrap_or_default(),
        "entity_id": row.try_get::<Option<i64>, _>("entity_id").ok().flatten(),
        "entity_uuid": row.try_get::<Option<String>, _>("entity_uuid").ok().flatten(),
        "actor_type": row.try_get::<String, _>("actor_type").unwrap_or_default(),
        "actor_name": row.try_get::<Option<String>, _>("actor_name").ok().flatten(),
        "actor_endpoint_id": row.try_get::<Option<String>, _>("actor_endpoint_id").ok().flatten(),
        "summary": row.try_get::<String, _>("summary").unwrap_or_default(),
        "details": json_column(row, "details").unwrap_or(Value::Null),
        "severity": row.try_get::<String, _>("severity").unwrap_or_default(),
        "created_at": row.try_get::<Option<String>, _>("created_at").ok().flatten(),
    })
}

async fn merge_json_flag(pool: &DbPool, table: &str, column: &str, id: i64, key: &str) -> BackendResult<()> {
    let raw: Option<String> = sqlx::query_scalar(&format!("SELECT {column} FROM {table} WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool.inner())
        .await
        .map_err(|e| e.to_string())?
        .flatten();
    let mut map = raw
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    map.insert(key.to_string(), Value::Bool(true));
    sqlx::query(&format!("UPDATE {table} SET {column} = ?, updated_at = datetime('now') WHERE id = ?"))
        .bind(Value::Object(map).to_string())
        .bind(id)
        .execute(pool.inner())
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn contact_name(contact: &Value) -> Option<String> {
    ["name", "local_name", "nickname"]
        .iter()
        .find_map(|k| contact.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()))
        .map(str::to_string)
}

#[async_trait]
impl CoreBackend for CoreMcpBackend {
    async fn setting(&self, key: &str) -> Option<Value> {
        let pool = self.state.pool().await?;
        let raw = crate::preferences::get_setting_raw(&pool, key).await?;
        Some(serde_json::from_str(&raw).unwrap_or(Value::String(raw)))
    }

    async fn put_setting(&self, key: &str, value: &Value) -> BackendResult<()> {
        let pool = self.pool().await?;
        self.state.set_setting(&pool, key, value).await.map_err(|e| e.to_string())
    }

    async fn installed_packages(&self) -> InstalledPackages {
        let manifests = |kind: &str| -> Vec<Value> {
            crate::packages::manifest::scan_raw_packages(self.state.package_roots(), kind)
                .into_iter()
                .filter(|(_, m)| m.get("slug").and_then(Value::as_str).is_some())
                .map(|(_, m)| m)
                .collect()
        };
        InstalledPackages { plugins: manifests("plugins"), widgets: manifests("widgets") }
    }

    async fn projects(&self) -> BackendResult<Vec<Value>> {
        let pool = self.pool().await?;
        let rows: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT name, path FROM projects ORDER BY name LIMIT 50")
                .fetch_all(pool.inner())
                .await
                .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(name, path)| {
                let mut project = serde_json::Map::new();
                if !name.is_empty() {
                    project.insert("name".into(), json!(name));
                }
                if let Some(path) = path.filter(|p| !p.is_empty()) {
                    project.insert("path".into(), json!(path));
                }
                Value::Object(project)
            })
            .collect())
    }

    async fn p2p_ca_status(&self) -> BackendResult<Value> {
        ok_body(p2p_routes::get_ca_status(State(self.state.clone())).await).await
    }

    async fn p2p_mailbox_diagnostics(&self) -> BackendResult<Value> {
        ok_body(p2p_routes::get_mailbox_diagnostics(State(self.state.clone())).await).await
    }

    async fn p2p_peer_agents(&self) -> BackendResult<Vec<Value>> {
        let body = ok_body(p2p_routes::get_peer_agents(State(self.state.clone())).await).await?;
        Ok(match body {
            Value::Array(agents) => agents,
            Value::Object(mut obj) => match obj.remove("peer_agents") {
                Some(Value::Array(agents)) => agents,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        })
    }

    async fn p2p_create_pairing(&self, label: Option<String>) -> BackendResult<Value> {
        let body = Bytes::from(json!({ "label": label }).to_string());
        ok_body(p2p_routes::pairing_create(State(self.state.clone()), body).await).await
    }

    async fn p2p_join_pairing(&self, pin_or_token: &str, device_name: &str) -> BackendResult<Value> {
        let endpoint_id = match &self.state.p2p_node {
            Some(node) => node.endpoint_id().to_string(),
            None => self.state.p2p_service().endpoint_id(),
        };
        if endpoint_id.is_empty() {
            return Err(dlabs_mcp::backend::P2P_UNAVAILABLE.to_string());
        }
        let ca_pubkey = self
            .p2p_ca_status()
            .await
            .ok()
            .and_then(|s| s.get("ca_pubkey").and_then(Value::as_str).map(str::to_string));
        let payload = json!({
            "pin": pin_or_token,
            "endpoint_id": endpoint_id,
            "name": device_name,
            "ca_pubkey": ca_pubkey,
        });
        ok_body(p2p_routes::pairing_join(State(self.state.clone()), Json(payload)).await).await
    }

    async fn daemons_status(&self) -> BackendResult<Value> {
        Ok(self.state.daemon_health().get_daemons_status().await)
    }

    async fn restart_daemon(&self, slug: &str, reason: &str) -> BackendResult<Value> {
        let reason = Some(reason).filter(|r| !r.is_empty());
        system::execute_action(&self.state, slug, "restart", reason, "agent", "AI Autonomous Agent").await
    }

    async fn dsystem_items(&self) -> BackendResult<Value> {
        ok_body(crate::packages::dsystem_items(State(self.state.clone())).await).await
    }

    async fn dsystem_uninstall(&self, _kind: &str, slug: &str, purge: bool) -> BackendResult<Value> {
        let payload = crate::packages::UninstallPayload { slug: slug.to_string(), purge: Some(purge), force: None };
        ok_body(crate::packages::uninstall_package(State(self.state.clone()), Json(payload)).await).await
    }

    async fn create_task(&self, task: NewTask) -> BackendResult<Value> {
        let pool = self.pool().await?;
        let tags = task.tags.map(|t| Value::Array(t).to_string());
        let metadata = (!task.metadata.is_empty()).then(|| Value::Object(task.metadata).to_string());
        let id = sqlx::query(
            "INSERT INTO workspace_tasks (uuid, title, description, status, priority, due_date, tags, metadata, created_at, updated_at)
             VALUES (?, ?, ?, 'todo', ?, ?, ?, ?, datetime('now'), datetime('now'))",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&task.title)
        .bind(&task.description)
        .bind(&task.priority)
        .bind(&task.due_date)
        .bind(tags)
        .bind(metadata)
        .execute(pool.inner())
        .await
        .map_err(|e| e.to_string())?
        .last_insert_rowid();
        self.find_task(id).await?.ok_or_else(|| format!("Task with ID {id} not found."))
    }

    async fn list_tasks(&self, query: TaskQuery) -> BackendResult<TaskPage> {
        let pool = self.pool().await?;
        let mut sql = "SELECT * FROM workspace_tasks WHERE 1=1".to_string();
        let mut binds = Vec::new();
        if let Some(status) = query.status.filter(|s| !s.is_empty()) {
            sql.push_str(" AND status = ?");
            binds.push(status);
        }
        if let Some(priority) = query.priority.filter(|s| !s.is_empty()) {
            sql.push_str(" AND priority = ?");
            binds.push(priority);
        }
        sql.push_str(" ORDER BY CASE WHEN status = 'done' THEN 1 ELSE 0 END, due_date ASC, created_at DESC LIMIT ?");
        let mut q = sqlx::query(&sql);
        for b in &binds {
            q = q.bind(b);
        }
        let rows = q.bind(query.limit as i64).fetch_all(pool.inner()).await.map_err(|e| e.to_string())?;
        let count = |status: &'static str| {
            let pool = pool.clone();
            async move {
                count_matching(&pool, "SELECT count(*) FROM workspace_tasks WHERE status = ?", Some(status)).await
            }
        };
        let summary = json!({
            "total": count_matching(&pool, "SELECT count(*) FROM workspace_tasks", None).await,
            "todo": count("todo").await,
            "in_progress": count("in_progress").await,
            "done": count("done").await,
        });
        Ok(TaskPage { tasks: rows.iter().map(row_to_task_json).collect(), summary })
    }

    async fn find_task(&self, id: i64) -> BackendResult<Option<Value>> {
        let pool = self.pool().await?;
        Ok(sqlx::query("SELECT * FROM workspace_tasks WHERE id = ?")
            .bind(id)
            .fetch_optional(pool.inner())
            .await
            .map_err(|e| e.to_string())?
            .map(|row| row_to_task_json(&row)))
    }

    async fn update_task(&self, id: i64, changes: TaskChanges) -> BackendResult<Value> {
        let pool = self.pool().await?;
        let missing = || format!("Task with ID {id} not found.");
        let row = find_task_row(&pool, &id.to_string()).await.ok_or_else(missing)?;
        let completed_at: Option<String> = row.try_get("completed_at").ok().flatten();
        let mut sets: Vec<String> = Vec::new();
        let mut binds: Vec<Option<String>> = Vec::new();
        if let Some(title) = changes.title {
            sets.push("title = ?".into());
            binds.push(Some(title));
        }
        if let Some(description) = changes.description {
            sets.push("description = ?".into());
            binds.push(description);
        }
        if let Some(priority) = changes.priority {
            sets.push("priority = ?".into());
            binds.push(Some(priority));
        }
        if let Some(status) = changes.status {
            if status != "done" {
                sets.push("completed_at = NULL".into());
            } else if completed_at.is_none() {
                sets.push("completed_at = datetime('now')".into());
            }
            sets.push("status = ?".into());
            binds.push(Some(status));
        }
        if !sets.is_empty() {
            let sql = format!("UPDATE workspace_tasks SET {}, updated_at = datetime('now') WHERE id = ?", sets.join(", "));
            let mut q = sqlx::query(&sql);
            for b in &binds {
                q = q.bind(b);
            }
            q.bind(id).execute(pool.inner()).await.map_err(|e| e.to_string())?;
        }
        if changes.peer_data {
            merge_json_flag(&pool, "workspace_tasks", "metadata", id, "p2p_peer_data").await?;
        }
        self.find_task(id).await?.ok_or_else(missing)
    }

    async fn delegate_task(&self, id: i64, peer: &str, instructions: Option<&str>) -> BackendResult<Delegation> {
        let pool = self.pool().await?;
        let row = find_task_row(&pool, &id.to_string())
            .await
            .ok_or_else(|| format!("Task with ID {id} not found."))?;
        let state = &self.state;

        let contacts: Vec<Value> = match &state.p2p_node {
            Some(node) => node.contact_list(true).await,
            None => state
                .p2p_service()
                .list_contacts(true)
                .into_iter()
                .filter_map(|c| serde_json::to_value(c).ok())
                .collect(),
        };
        let needle = peer.trim();
        let resolved = contacts
            .iter()
            .find(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(needle))
            .or_else(|| {
                let lower = needle.to_lowercase();
                contacts.iter().find(|c| {
                    ["local_name", "nickname", "name"].iter().any(|k| {
                        c.get(*k).and_then(Value::as_str).is_some_and(|n| n.to_lowercase() == lower)
                    })
                })
            });
        let recipient = resolved
            .and_then(|c| c.get("endpoint_id").and_then(Value::as_str))
            .unwrap_or(needle)
            .to_string();
        if !is_hex64(&recipient) {
            return Err(format!("Contact or endpoint_id '{peer}' is not valid."));
        }
        let self_id = match &state.p2p_node {
            Some(node) => node.endpoint_id().to_string(),
            None => state.p2p_service().endpoint_id(),
        };
        if recipient == self_id {
            return Err("Cannot delegate a task to this node itself.".to_string());
        }

        let task = row_to_task_json(&row);
        let workflow_id: Option<i64> = row.try_get("workflow_id").ok().flatten();
        let mut workflow_meta = Value::Null;
        if let Some(wf_id) = workflow_id
            && let Some(wf) = sqlx::query("SELECT * FROM workspace_workflows WHERE id = ?")
                .bind(wf_id)
                .fetch_optional(pool.inner())
                .await
                .map_err(|e| e.to_string())?
        {
            let index = wf.try_get::<i64, _>("current_step_index").unwrap_or(0);
            let steps = json_column(&wf, "steps").and_then(|s| s.as_array().cloned()).unwrap_or_default();
            let current = steps.get(index as usize).cloned().unwrap_or_else(|| json!({}));
            workflow_meta = json!({
                "workflow_uuid": wf.try_get::<String, _>("uuid").unwrap_or_default(),
                "step_id": row.try_get::<Option<String>, _>("workflow_step_id").ok().flatten().map(|s| json!(s)).unwrap_or_else(|| current["step_id"].clone()),
                "step_index": index,
                "total_steps": steps.len(),
                "role": current["role"].as_str().unwrap_or("developer"),
            });
        }

        let artifact_rows = sqlx::query("SELECT * FROM workspace_workflow_artifacts WHERE task_id = ? OR (? IS NOT NULL AND workflow_id = ?)")
            .bind(id)
            .bind(workflow_id)
            .bind(workflow_id)
            .fetch_all(pool.inner())
            .await
            .map_err(|e| e.to_string())?;
        let artifacts: Vec<Value> = artifact_rows
            .iter()
            .map(|a| {
                json!({
                    "uuid": a.try_get::<String, _>("uuid").ok(),
                    "name": a.try_get::<String, _>("name").ok(),
                    "hash": a.try_get::<String, _>("hash").ok(),
                    "mime_type": a.try_get::<String, _>("mime_type").ok(),
                    "size_bytes": a.try_get::<i64, _>("size_bytes").ok(),
                    "workflow_step_id": a.try_get::<Option<String>, _>("workflow_step_id").ok().flatten(),
                    "creator_type": a.try_get::<Option<String>, _>("creator_type").ok().flatten(),
                    "creator_name": a.try_get::<Option<String>, _>("creator_name").ok().flatten(),
                })
            })
            .collect();

        let handover_id = uuid::Uuid::new_v4().to_string();
        let profile = p2p_routes::stored_agent_profile(state).await;
        let payload = json!({
            "handover_id": handover_id,
            "title": task["title"],
            "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
            "priority": task["priority"],
            "due_date": row.try_get::<Option<String>, _>("due_date").ok().flatten().map(|d| d.chars().take(10).collect::<String>()),
            "tags": task["tags"],
            "instructions": instructions,
            "workflow": workflow_meta,
            "artifacts": artifacts,
            "origin": {
                "endpoint_id": self_id,
                "agent_name": profile.get("name").cloned().unwrap_or_else(|| json!("DLabs AI Assistant")),
                "agent_role": profile.get("role").cloned().unwrap_or_else(|| json!("general")),
                "timestamp": iso_now(),
            },
        });

        if let Some(node) = &state.p2p_node {
            for a in &artifact_rows {
                let hash: String = a.try_get("hash").unwrap_or_default();
                let mime: String = a.try_get("mime_type").unwrap_or_default();
                if let Ok(bytes) = std::fs::read(get_blob_path(&state.workspace_root, &hash))
                    && let Err(error) = node.blob_send(&recipient, &mime, Bytes::from(bytes)).await
                {
                    tracing::debug!(%error, "artifact blob not sent; the peer pulls it later");
                }
            }
        }

        let message_id = format!("handover:{handover_id}");
        if let Some(mailbox) = &state.handover_mailbox {
            mailbox.send(recipient.clone(), "task_handover".into(), message_id, payload).await?;
        } else {
            let node = state.p2p_node.as_ref().ok_or("The P2P node is not running.")?;
            node.mailbox_send(&recipient, DAGENT_APP, "task_handover", &message_id, &payload.to_string())
                .await
                .map_err(|e| e.to_string())?;
        }

        let recipient_name = resolved.and_then(contact_name).unwrap_or_else(|| recipient.chars().take(12).collect());
        let mut metadata = task["metadata"].as_object().cloned().unwrap_or_default();
        metadata.insert(
            "p2p_delegated".into(),
            json!({
                "handover_id": handover_id,
                "recipient_endpoint_id": recipient,
                "recipient_name": recipient_name,
                "instructions": instructions,
                "workflow": workflow_meta,
                "delegated_at": iso_now(),
                "status": "dispatched",
            }),
        );
        sqlx::query("UPDATE workspace_tasks SET metadata = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(Value::Object(metadata).to_string())
            .bind(id)
            .execute(pool.inner())
            .await
            .map_err(|e| e.to_string())?;

        let title = task["title"].as_str().unwrap_or_default();
        let actor: String = self_id.chars().take(12).collect();
        log_activity(
            &pool,
            "p2p_handover_dispatched",
            "p2p",
            None,
            Some(&handover_id),
            "agent",
            &actor,
            &format!("Task '{title}' delegated to {recipient_name} via P2P."),
            Some(&json!({
                "handover_id": handover_id,
                "sender": self_id,
                "receiver": recipient,
                "task_id": id,
                "instructions": instructions,
            })),
            "info",
        )
        .await;

        Ok(Delegation { handover_id, recipient_endpoint_id: recipient })
    }

    async fn create_workflow(&self, workflow: NewWorkflow, peer_data: bool) -> BackendResult<Value> {
        let pool = self.pool().await?;
        let steps = workflow_relay::steps_for(&self.state, &workflow.assignees).await?;
        let mut context: Map<String, Value> = workflow.initial_context;
        if peer_data {
            context.insert("p2p_peer_data".into(), Value::Bool(true));
        }
        let uuid = uuid::Uuid::new_v4().to_string();
        let id = sqlx::query(
            "INSERT INTO workspace_workflows (uuid, title, description, status, current_step_index, steps, context, created_by, created_at, updated_at)
             VALUES (?, ?, ?, 'active', 0, ?, ?, ?, datetime('now'), datetime('now'))",
        )
        .bind(&uuid)
        .bind(&workflow.title)
        .bind(&workflow.description)
        .bind(Value::Array(steps.clone()).to_string())
        .bind(Value::Object(context).to_string())
        .bind(&workflow.created_by)
        .execute(pool.inner())
        .await
        .map_err(|e| e.to_string())?
        .last_insert_rowid();

        log_activity(
            &pool,
            "workflow_started",
            "workflow",
            Some(id),
            Some(&uuid),
            "agent",
            &workflow.created_by,
            &format!("Alur kerja '{}' dimulai.", workflow.title),
            Some(&json!({ "total_steps": steps.len() })),
            "info",
        )
        .await;

        workflow_relay::start(&self.state, &pool, id).await;
        self.workflow_row(&pool, id).await
    }

    async fn list_workflows(&self, status: Option<&str>) -> BackendResult<WorkflowPage> {
        let pool = self.pool().await?;
        let status = status.filter(|s| matches!(*s, "active" | "completed" | "paused" | "failed"));
        let sql = match status {
            Some(_) => "SELECT * FROM workspace_workflows WHERE status = ? ORDER BY id DESC LIMIT 50",
            None => "SELECT * FROM workspace_workflows ORDER BY id DESC LIMIT 50",
        };
        let mut q = sqlx::query(sql);
        if let Some(s) = status {
            q = q.bind(s);
        }
        let rows = q.fetch_all(pool.inner()).await.map_err(|e| e.to_string())?;
        let count = |s: &'static str| {
            let pool = pool.clone();
            async move { count_matching(&pool, "SELECT count(*) FROM workspace_workflows WHERE status = ?", Some(s)).await }
        };
        let summary = json!({
            "total": count_matching(&pool, "SELECT count(*) FROM workspace_workflows", None).await,
            "active": count("active").await,
            "completed": count("completed").await,
        });
        Ok(WorkflowPage { workflows: rows.iter().map(workflow_json).collect(), summary })
    }

    async fn find_workflow(&self, key: WorkflowKey) -> BackendResult<Option<Value>> {
        let pool = self.pool().await?;
        let row = match key {
            WorkflowKey::Uuid(uuid) => {
                sqlx::query("SELECT * FROM workspace_workflows WHERE uuid = ? LIMIT 1")
                    .bind(uuid)
                    .fetch_optional(pool.inner())
                    .await
            }
            WorkflowKey::Id(id) => {
                sqlx::query("SELECT * FROM workspace_workflows WHERE id = ? LIMIT 1")
                    .bind(id)
                    .fetch_optional(pool.inner())
                    .await
            }
        }
        .map_err(|e| e.to_string())?;
        Ok(row.map(|r| workflow_json(&r)))
    }

    async fn advance_workflow(&self, id: i64, step_result: Value, peer_data: bool) -> BackendResult<Advanced> {
        let pool = self.pool().await?;
        let current = self.workflow_row(&pool, id).await?;
        let index = current["current_step_index"].as_u64().unwrap_or(0) as usize;
        let task_id = current["steps"].get(index).and_then(|s| s["task_id"].as_i64());
        mark_step_advanced(&pool, id, &step_result).await;
        workflow_relay::close_task(&pool, task_id).await;
        let dispatch = workflow_relay::dispatch_current_step(&self.state, &pool, id).await;
        if peer_data {
            merge_json_flag(&pool, "workspace_workflows", "context", id, "p2p_peer_data").await?;
        }
        Ok(Advanced { workflow: self.workflow_row(&pool, id).await?, delegation: dispatch.status, note: dispatch.note })
    }

    async fn store_artifact(&self, artifact: NewArtifact) -> BackendResult<Value> {
        let pool = self.pool().await?;
        let task_id = match artifact.task_id {
            Some(id) => self.find_task(id).await?.map(|_| id),
            None => None,
        };
        let payload = json!({
            "name": artifact.name,
            "content": artifact.content,
            "mime_type": artifact.mime_type,
            "step_id": artifact.step_id,
            "task_id": task_id,
            "creator_type": "agent",
            "creator_name": artifact.creator_name,
        });
        let body = ok_body(
            artifacts::store_artifact(State(self.state.clone()), Path(artifact.workflow_uuid.clone()), Json(payload)).await,
        )
        .await?;
        let uuid = body["artifact"]["uuid"].as_str().unwrap_or_default();
        let stored = self.find_artifact(uuid).await?.ok_or("The artifact was not stored.")?;
        if artifact.peer_data
            && let Some(wf_id) = stored["workflow_id"].as_i64()
        {
            merge_json_flag(&pool, "workspace_workflows", "context", wf_id, "p2p_peer_data").await?;
        }
        Ok(stored)
    }

    async fn list_artifacts(&self, workflow_id: i64) -> BackendResult<Vec<Value>> {
        let pool = self.pool().await?;
        let rows = sqlx::query("SELECT * FROM workspace_workflow_artifacts WHERE workflow_id = ? ORDER BY id DESC")
            .bind(workflow_id)
            .fetch_all(pool.inner())
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows.iter().map(artifact_json).collect())
    }

    async fn find_artifact(&self, uuid_or_hash: &str) -> BackendResult<Option<Value>> {
        let pool = self.pool().await?;
        Ok(sqlx::query("SELECT * FROM workspace_workflow_artifacts WHERE uuid = ? OR hash = ? LIMIT 1")
            .bind(uuid_or_hash)
            .bind(uuid_or_hash)
            .fetch_optional(pool.inner())
            .await
            .map_err(|e| e.to_string())?
            .map(|r| artifact_json(&r)))
    }

    async fn preview_artifact(&self, artifact_uuid: &str, max_chars: usize) -> BackendResult<Value> {
        let pool = self.pool().await?;
        let row = sqlx::query("SELECT * FROM workspace_workflow_artifacts WHERE uuid = ? LIMIT 1")
            .bind(artifact_uuid)
            .fetch_optional(pool.inner())
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Artifact not found.")?;
        let name: String = row.try_get("name").unwrap_or_default();
        let hash: String = row.try_get("hash").unwrap_or_default();
        let mime: String = row.try_get("mime_type").unwrap_or_else(|_| "text/plain".to_string());
        let size: i64 = row.try_get("size_bytes").unwrap_or(0);
        let textual = is_textual(&mime, &name);
        let raw = textual
            .then(|| std::fs::read(get_blob_path(&self.state.workspace_root, &hash)).ok())
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let total_chars = raw.as_ref().map_or(0, |s| s.chars().count());
        let truncated = total_chars > max_chars;
        let content = raw.map(|s| if truncated { s.chars().take(max_chars).collect() } else { s });
        Ok(json!({
            "uuid": row.try_get::<String, _>("uuid").unwrap_or_default(),
            "name": name,
            "hash": hash,
            "mime_type": mime,
            "size_bytes": size,
            "formatted_size": formatted_size(size),
            "creator_type": row.try_get::<Option<String>, _>("creator_type").ok().flatten(),
            "creator_name": row.try_get::<Option<String>, _>("creator_name").ok().flatten(),
            "is_textual": textual,
            "is_diff": is_diff(&mime, &name),
            "is_markdown": is_markdown(&mime, &name),
            "is_json": is_json(&mime, &name),
            "is_image": is_image(&mime),
            "content": content,
            "truncated": truncated,
            "total_chars": total_chars,
            "created_at": row.try_get::<Option<String>, _>("created_at").ok().flatten(),
        }))
    }

    async fn activities(&self, filter: ActivityFilter) -> BackendResult<Vec<Value>> {
        let pool = self.pool().await?;
        let mut sql = "SELECT * FROM workspace_activities WHERE 1=1".to_string();
        let mut binds = Vec::new();
        for (column, value) in [
            ("entity_type", filter.entity_type),
            ("entity_uuid", filter.entity_uuid),
            ("actor_type", filter.actor_type),
            ("severity", filter.severity),
        ] {
            if let Some(v) = value.filter(|v| !v.is_empty()) {
                sql.push_str(&format!(" AND {column} = ?"));
                binds.push(v);
            }
        }
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        let mut q = sqlx::query(&sql);
        for b in &binds {
            q = q.bind(b);
        }
        let rows = q.bind(filter.limit as i64).fetch_all(pool.inner()).await.map_err(|e| e.to_string())?;
        Ok(rows.iter().map(activity_json).collect())
    }

    async fn session_peer_data(&self, session: &str) -> Option<bool> {
        let (status, body) = self.ai_chat(Method::GET, session, "state").await?;
        if !status.is_success() {
            return None;
        }
        body.get("peer_data").and_then(Value::as_bool)
    }

    async fn session_scope(&self, session: &str) -> Option<Value> {
        let (status, body) = self.ai_chat(Method::GET, session, "state").await?;
        if !status.is_success() {
            return None;
        }
        body.get("scope").filter(|v| !v.is_null()).cloned()
    }

    async fn mark_session_peer_data(&self, session: &str) {
        match self.ai_chat(Method::POST, session, "peer-data").await {
            Some((status, _)) if status.is_success() => {}
            other => tracing::debug!(status = ?other.map(|(s, _)| s), "chat peer-data mark not applied"),
        }
    }
}
