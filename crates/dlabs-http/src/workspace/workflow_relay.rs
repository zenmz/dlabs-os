//! Hands the active workflow step to the contact the owner picked for it; every other outcome is exactly one local card.

use crate::router::AppState;
use crate::workspace::activities::log_activity;
use crate::workspace::iso_now;
use crate::workspace::workflows::{default_pipeline, mark_step_advanced};
use dlabs_db::DbPool;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::pin::Pin;

pub type MailboxFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

pub const DAGENT_APP: &str = "dagent";

/// Agent-mesh refusal for a legacy handover from `sender` (a `RefusalReason` code such as `not_member`), or `None` to accept.
pub type HandoverGate = std::sync::Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Outgoing `dagent` mailbox transport; the embedded node by default, swappable in tests.
pub trait HandoverMailbox: Send + Sync {
    fn send(&self, to: String, msg_type: String, id: String, payload: Value) -> MailboxFuture;
}

/// The result of routing the active step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub status: String,
    pub note: Option<String>,
}

impl Dispatch {
    fn new(status: impl Into<String>, note: Option<&str>) -> Self {
        Self { status: status.into(), note: note.map(str::to_string) }
    }
}

struct Peer {
    endpoint_id: String,
    name: String,
}

struct Workflow {
    id: i64,
    uuid: String,
    description: Option<String>,
    status: String,
    index: usize,
    steps: Vec<Value>,
}

impl Workflow {
    fn current(&self) -> Option<&Value> {
        self.steps.get(self.index)
    }
}

async fn contacts(state: &AppState) -> Vec<Value> {
    match &state.p2p_node {
        Some(node) => node.contact_list(true).await,
        None => state
            .p2p_service()
            .list_contacts(true)
            .into_iter()
            .filter_map(|c| serde_json::to_value(c).ok())
            .collect(),
    }
}

fn display_name(contact: &Value, endpoint_id: &str) -> String {
    ["local_name", "nickname", "name"]
        .iter()
        .find_map(|k| contact.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()))
        .map(str::to_string)
        .unwrap_or_else(|| endpoint_id.chars().take(12).collect())
}

/// An exact endpoint id, or a contact name that matches exactly one trusted contact.
async fn trusted_peer(state: &AppState, name_or_id: &str) -> Option<Peer> {
    let needle = name_or_id.trim().to_lowercase();
    let trusted: Vec<Peer> = contacts(state)
        .await
        .iter()
        .filter(|c| c.get("trusted").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|c| {
            let id = c.get("endpoint_id").and_then(Value::as_str)?.to_string();
            Some(Peer { name: display_name(c, &id), endpoint_id: id })
        })
        .collect();
    if let Some(i) = trusted.iter().position(|p| p.endpoint_id == needle) {
        return trusted.into_iter().nth(i);
    }
    let mut named = trusted.into_iter().filter(|p| p.name.to_lowercase() == needle);
    match (named.next(), named.next()) {
        (Some(peer), None) => Some(peer),
        _ => None,
    }
}

async fn is_known_contact(state: &AppState, endpoint_id: &str) -> bool {
    contacts(state)
        .await
        .iter()
        .any(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(endpoint_id))
}

fn self_endpoint_id(state: &AppState) -> String {
    match &state.p2p_node {
        Some(node) => node.endpoint_id().to_string(),
        None => state.p2p_service().endpoint_id(),
    }
}

async fn send(state: &AppState, to: &str, msg_type: &str, id: &str, payload: Value) -> Result<(), String> {
    if let Some(mailbox) = &state.handover_mailbox {
        return mailbox.send(to.to_string(), msg_type.to_string(), id.to_string(), payload).await;
    }
    let Some(node) = &state.p2p_node else {
        return Err("The P2P node is not running.".to_string());
    };
    node.mailbox_send(to, DAGENT_APP, msg_type, id, &payload.to_string())
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The default pipeline with the picked contact per role (role => endpoint id or exact contact name).
pub async fn steps_for(state: &AppState, assignees: &Map<String, Value>) -> Result<Vec<Value>, String> {
    let mut steps = default_pipeline();
    let picked: Vec<(&String, &Value)> = assignees
        .iter()
        .filter(|(_, v)| !v.is_null() && v.as_str() != Some(""))
        .collect();
    let unknown: Vec<&str> = picked
        .iter()
        .map(|(role, _)| role.as_str())
        .filter(|role| !steps.iter().any(|s| s["role"] == *role))
        .collect();
    if !unknown.is_empty() {
        return Err(format!("Unknown workflow role: {}.", unknown.join(", ")));
    }
    for (role, value) in picked {
        let peer = match value.as_str() {
            Some(v) => trusted_peer(state, v).await,
            None => None,
        };
        let Some(peer) = peer else {
            return Err(format!("The assignee for role '{role}' is not a trusted contact."));
        };
        if let Some(step) = steps.iter_mut().find(|s| s["role"] == *role.as_str()) {
            step["assignee_peer_id"] = json!(peer.endpoint_id);
        }
    }
    Ok(steps)
}

async fn load(pool: &DbPool, id: i64) -> Option<Workflow> {
    let row = sqlx::query("SELECT * FROM workspace_workflows WHERE id = ?")
        .bind(id)
        .fetch_optional(pool.inner())
        .await
        .ok()??;
    Some(Workflow {
        id,
        uuid: row.try_get("uuid").unwrap_or_default(),
        description: row.try_get("description").ok(),
        status: row.try_get("status").unwrap_or_default(),
        index: row.try_get::<i64, _>("current_step_index").unwrap_or(0) as usize,
        steps: row
            .try_get::<Option<String>, _>("steps")
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
    })
}

async fn save_steps(pool: &DbPool, id: i64, steps: &[Value]) {
    let _ = sqlx::query("UPDATE workspace_workflows SET steps = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(serde_json::to_string(steps).unwrap_or_else(|_| "[]".to_string()))
        .bind(id)
        .execute(pool.inner())
        .await;
}

async fn insert_step_task(pool: &DbPool, wf: &Workflow, step: &Value, status: &str) -> Option<i64> {
    let role = step["role"].as_str().unwrap_or("general");
    let title = format!(
        "[Step {}/{}: {role}] {}",
        wf.index,
        wf.steps.len(),
        step["title"].as_str().unwrap_or_default()
    );
    let description = step["instructions"].as_str().map(str::to_string).or_else(|| wf.description.clone());
    sqlx::query(
        "INSERT INTO workspace_tasks (uuid, workflow_id, workflow_step_id, title, description, status, priority, tags, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 'high', ?, datetime('now'), datetime('now'))",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(wf.id)
    .bind(step["step_id"].as_str())
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(json!(["workflow", role]).to_string())
    .execute(pool.inner())
    .await
    .ok()
    .map(|r| r.last_insert_rowid())
}

async fn create_local_task(pool: &DbPool, mut wf: Workflow) {
    let Some(step) = wf.current().cloned() else { return };
    let task_id = insert_step_task(pool, &wf, &step, "todo").await;
    let idx = wf.index;
    wf.steps[idx]["task_id"] = json!(task_id);
    wf.steps[idx]["assignee_peer_id"] = Value::Null;
    save_steps(pool, wf.id, &wf.steps).await;
}

async fn delegate_step(state: &AppState, pool: &DbPool, mut wf: Workflow, peer: &Peer) -> Result<(), String> {
    let step = wf.current().cloned().ok_or("Workflow has no active step to delegate.")?;
    let task_id = insert_step_task(pool, &wf, &step, "in_progress")
        .await
        .ok_or("Could not create the step card.")?;
    let handover_id = uuid::Uuid::new_v4().to_string();
    let workflow_meta = json!({
        "workflow_uuid": wf.uuid,
        "step_id": step["step_id"],
        "step_index": wf.index,
        "total_steps": wf.steps.len(),
        "role": step["role"],
    });
    let artifacts: Vec<Value> = sqlx::query(
        "SELECT uuid, name, hash, mime_type, size_bytes, workflow_step_id, creator_type, creator_name
         FROM workspace_workflow_artifacts WHERE task_id = ? OR workflow_id = ?",
    )
    .bind(task_id)
    .bind(wf.id)
    .fetch_all(pool.inner())
    .await
    .unwrap_or_default()
    .iter()
    .map(|r| {
        json!({
            "uuid": r.try_get::<String, _>("uuid").ok(),
            "name": r.try_get::<String, _>("name").ok(),
            "hash": r.try_get::<String, _>("hash").ok(),
            "mime_type": r.try_get::<String, _>("mime_type").ok(),
            "size_bytes": r.try_get::<i64, _>("size_bytes").ok(),
            "workflow_step_id": r.try_get::<Option<String>, _>("workflow_step_id").ok().flatten(),
            "creator_type": r.try_get::<String, _>("creator_type").ok(),
            "creator_name": r.try_get::<String, _>("creator_name").ok(),
        })
    })
    .collect();
    let profile = crate::p2p_routes::stored_agent_profile(state).await;
    let role = step["role"].as_str().unwrap_or("general");
    let payload = json!({
        "handover_id": handover_id,
        "title": format!("[Step {}/{}: {role}] {}", wf.index, wf.steps.len(), step["title"].as_str().unwrap_or_default()),
        "description": step["instructions"].as_str().map(str::to_string).or_else(|| wf.description.clone()),
        "priority": "high",
        "due_date": null,
        "tags": ["workflow", role],
        "instructions": step["instructions"],
        "workflow": workflow_meta,
        "artifacts": artifacts,
        "origin": {
            "endpoint_id": self_endpoint_id(state),
            "agent_name": profile.get("name").cloned().unwrap_or_else(|| json!("DLabs AI Assistant")),
            "agent_role": profile.get("role").cloned().unwrap_or_else(|| json!("general")),
            "timestamp": iso_now(),
        },
    });

    if let Err(e) = send(state, &peer.endpoint_id, "task_handover", &format!("handover:{handover_id}"), payload).await {
        // callers make the local card themselves when the send fails
        let _ = sqlx::query("DELETE FROM workspace_tasks WHERE id = ?").bind(task_id).execute(pool.inner()).await;
        return Err(e);
    }

    let metadata = json!({
        "p2p_delegated": {
            "handover_id": handover_id,
            "recipient_endpoint_id": peer.endpoint_id,
            "recipient_name": peer.name,
            "instructions": step["instructions"],
            "workflow": workflow_meta,
            "delegated_at": iso_now(),
            "status": "dispatched",
        }
    });
    let _ = sqlx::query("UPDATE workspace_tasks SET metadata = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(metadata.to_string())
        .bind(task_id)
        .execute(pool.inner())
        .await;
    let idx = wf.index;
    wf.steps[idx]["assignee_peer_id"] = json!(peer.endpoint_id);
    wf.steps[idx]["task_id"] = json!(task_id);
    save_steps(pool, wf.id, &wf.steps).await;

    log_activity(
        pool,
        "p2p_handover_dispatched",
        "p2p",
        Some(task_id),
        Some(&handover_id),
        "system",
        "P2P Handover",
        &format!("Workflow step delegated to {} via P2P.", peer.name),
        Some(&json!({ "task_id": task_id, "workflow_uuid": wf.uuid })),
        "info",
    )
    .await;
    Ok(())
}

/// Sends a new workflow's first step when it has an assignee; without one it stays on the workflow screen.
pub async fn start(state: &AppState, pool: &DbPool, workflow_id: i64) {
    let Some(wf) = load(pool, workflow_id).await else { return };
    if wf.current().and_then(|s| s["assignee_peer_id"].as_str()).is_some_and(|s| !s.is_empty()) {
        dispatch_current_step(state, pool, workflow_id).await;
    }
}

pub async fn dispatch_current_step(state: &AppState, pool: &DbPool, workflow_id: i64) -> Dispatch {
    let Some(wf) = load(pool, workflow_id).await else {
        return Dispatch::new("workflow_completed", None);
    };
    let Some(step) = wf.current().filter(|_| wf.status == "active").cloned() else {
        return Dispatch::new("workflow_completed", None);
    };
    let assignee = step["assignee_peer_id"].as_str().unwrap_or_default();
    if assignee.is_empty() {
        create_local_task(pool, wf).await;
        return Dispatch::new("assigned_to_local_task", None);
    }
    let Some(peer) = trusted_peer(state, assignee).await else {
        create_local_task(pool, wf).await;
        return Dispatch::new("assigned_to_local_task", Some("The assignee is not a trusted contact."));
    };
    match delegate_step(state, pool, wf, &peer).await {
        Ok(()) => Dispatch::new(format!("delegated_to_peer:{} Agent", peer.name), None),
        Err(error) => {
            tracing::warn!(%error, "workflow step handover failed; keeping it local");
            if let Some(wf) = load(pool, workflow_id).await {
                create_local_task(pool, wf).await;
            }
            Dispatch::new("fallback_local_task", None)
        }
    }
}

/// Closes the card of a finished step, so advancing by hand leaves no open duplicate.
pub async fn close_task(pool: &DbPool, task_id: Option<i64>) {
    let Some(id) = task_id else { return };
    let _ = sqlx::query(
        "UPDATE workspace_tasks SET status = 'done', completed_at = datetime('now'), updated_at = datetime('now') WHERE id = ?",
    )
    .bind(id)
    .execute(pool.inner())
    .await;
}

struct Delegated {
    task_id: i64,
    workflow_id: Option<i64>,
    step_id: Option<String>,
    status: String,
    metadata: Value,
}

impl Delegated {
    fn field(&self, key: &str) -> Option<&str> {
        self.metadata["p2p_delegated"][key].as_str()
    }
    fn settled(&self) -> bool {
        matches!(self.field("status"), Some("completed" | "rejected"))
    }
}

async fn find_delegated(pool: &DbPool, handover_id: &str) -> Option<Delegated> {
    let row = sqlx::query(
        "SELECT * FROM workspace_tasks WHERE json_extract(metadata, '$.p2p_delegated.handover_id') = ? LIMIT 1",
    )
    .bind(handover_id)
    .fetch_optional(pool.inner())
    .await
    .ok()??;
    let metadata: Value = row
        .try_get::<Option<String>, _>("metadata")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())?;
    metadata["p2p_delegated"].as_object()?;
    Some(Delegated {
        task_id: row.try_get("id").ok()?,
        workflow_id: row.try_get("workflow_id").ok().flatten(),
        step_id: row.try_get("workflow_step_id").ok().flatten(),
        status: row.try_get("status").unwrap_or_default(),
        metadata,
    })
}

/// Writes the new delegation state only while it is still open, so a redelivered message cannot apply twice.
async fn settle(pool: &DbPool, task: &Delegated, metadata: &Value, task_status: Option<&str>) -> bool {
    let sql = match task_status {
        Some("done") => "UPDATE workspace_tasks SET metadata = ?, status = 'done', completed_at = datetime('now'), updated_at = datetime('now')
             WHERE id = ? AND COALESCE(json_extract(metadata, '$.p2p_delegated.status'), '') NOT IN ('completed', 'rejected')",
        _ => "UPDATE workspace_tasks SET metadata = ?, updated_at = datetime('now')
             WHERE id = ? AND COALESCE(json_extract(metadata, '$.p2p_delegated.status'), '') NOT IN ('completed', 'rejected')",
    };
    sqlx::query(sql)
        .bind(metadata.to_string())
        .bind(task.task_id)
        .execute(pool.inner())
        .await
        .is_ok_and(|r| r.rows_affected() == 1)
}

/// The assignee refused: its card becomes the local card, unless the step already moved on.
async fn take_back(pool: &DbPool, task: &Delegated) {
    let Some(wf_id) = task.workflow_id else { return };
    if task.status == "done" {
        return;
    }
    let Some(mut wf) = load(pool, wf_id).await else { return };
    let _ = sqlx::query("UPDATE workspace_tasks SET status = 'todo', updated_at = datetime('now') WHERE id = ?")
        .bind(task.task_id)
        .execute(pool.inner())
        .await;
    for step in wf.steps.iter_mut() {
        if step["step_id"].as_str().is_some() && step["step_id"].as_str() == task.step_id.as_deref() {
            step["assignee_peer_id"] = Value::Null;
        }
    }
    save_steps(pool, wf.id, &wf.steps).await;
}

/// Handles one inbound `dagent` mailbox frame (`type`, `app`, `msg_type`, `sender`, `payload` as a JSON string).
pub async fn handle_inbound(state: &AppState, frame: &Value) {
    if frame["type"] != "mailbox" || frame["app"] != DAGENT_APP {
        return;
    }
    let Some(pool) = state.pool().await else { return };
    let sender = frame["sender"].as_str().unwrap_or_default();
    let data: Value = match &frame["payload"] {
        Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
        other => other.clone(),
    };
    let handover_id = data["handover_id"].as_str().unwrap_or_default();
    if sender.is_empty() || handover_id.is_empty() {
        return;
    }
    match frame["msg_type"].as_str() {
        Some("task_handover_ack") => on_ack(&pool, sender, handover_id, &data).await,
        Some("task_handover_reject") => on_reject(&pool, sender, handover_id, &data).await,
        Some("task_step_completed") => on_step_completed(state, &pool, sender, handover_id, &data).await,
        Some("task_handover") => on_handover(state, &pool, sender, handover_id, frame, &data).await,
        _ => {}
    }
}

async fn send_quietly(state: &AppState, to: &str, msg_type: &str, id: &str, payload: Value) {
    if let Err(error) = send(state, to, msg_type, id, payload).await {
        tracing::debug!(%error, msg_type, "dagent reply not sent; the sender may be offline");
    }
}

async fn send_ack(state: &AppState, sender: &str, handover_id: &str, task_id: i64) {
    let payload = json!({ "handover_id": handover_id, "received_task_id": task_id, "received_at": iso_now() });
    send_quietly(state, sender, "task_handover_ack", &format!("ack:{handover_id}"), payload).await;
}

/// Stores a handover from a known contact as a local card and acknowledges it; a refused one is answered with a reject.
async fn on_handover(state: &AppState, pool: &DbPool, sender: &str, handover_id: &str, frame: &Value, data: &Value) {
    if !data.is_object() || !is_known_contact(state, sender).await {
        return;
    }
    if let Some(reason) = state.handover_gate.as_ref().and_then(|gate| gate(sender)) {
        tracing::info!(
            sender,
            reason = %reason,
            message_id = %format!("dagent:{}", frame["id"].as_str().unwrap_or(handover_id)),
            "legacy handover refused"
        );
        let payload = json!({ "handover_id": handover_id, "reason": reason });
        send_quietly(state, sender, "task_handover_reject", &format!("reject:{handover_id}"), payload).await;
        return;
    }

    // at-least-once delivery: re-ACK a handover that is already stored
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM workspace_tasks WHERE json_extract(metadata, '$.p2p_provenance.handover_id') = ? LIMIT 1",
    )
    .bind(handover_id)
    .fetch_optional(pool.inner())
    .await
    .ok()
    .flatten();
    if let Some(task_id) = existing {
        send_ack(state, sender, handover_id, task_id).await;
        return;
    }

    let origin = &data["origin"];
    let agent_name = origin["agent_name"].as_str().unwrap_or("Peer Agent").to_string();
    let agent_role = origin["agent_role"].as_str().unwrap_or("peer").to_string();
    let priority = data["priority"]
        .as_str()
        .filter(|p| matches!(*p, "low" | "medium" | "high" | "urgent"))
        .unwrap_or("medium");
    let workflow_meta = data["workflow"].as_object().map(|w| Value::Object(w.clone()));
    let role = workflow_meta.as_ref().and_then(|w| w["role"].as_str()).filter(|r| !r.is_empty());

    let mut tags: Vec<String> = Vec::new();
    let extra = ["p2p", "handover"].into_iter().chain(workflow_meta.as_ref().map(|_| "workflow")).chain(role);
    for tag in data["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).chain(extra) {
        if !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_string());
        }
    }

    let provenance = json!({
        "handover_id": handover_id,
        "origin_endpoint_id": sender,
        "origin_agent_name": agent_name,
        "origin_agent_role": agent_role,
        "delegated_at": origin.get("timestamp").cloned().unwrap_or_else(|| json!(iso_now())),
        "instructions": data["instructions"].as_str().unwrap_or_default(),
        "workflow": workflow_meta,
    });
    let prefix = role.map(|r| format!("[Handover: {r}] ")).unwrap_or_else(|| "[Handover] ".to_string());
    let title = format!("{prefix}{}", data["title"].as_str().unwrap_or("Untitled Task").trim());

    let Ok(inserted) = sqlx::query(
        "INSERT INTO workspace_tasks (uuid, title, description, status, priority, due_date, tags, metadata, created_at, updated_at)
         VALUES (?, ?, ?, 'todo', ?, ?, ?, ?, datetime('now'), datetime('now'))",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&title)
    .bind(data["description"].as_str())
    .bind(priority)
    .bind(data["due_date"].as_str())
    .bind(json!(tags).to_string())
    .bind(json!({ "p2p_provenance": provenance }).to_string())
    .execute(pool.inner())
    .await
    else {
        return;
    };
    let task_id = inserted.last_insert_rowid();

    sync_inbound_artifacts(state, pool, sender, task_id, data, workflow_meta.as_ref(), &agent_name).await;

    log_activity(
        pool,
        "p2p_handover_received",
        "p2p",
        Some(task_id),
        Some(handover_id),
        "system",
        "P2P Handover",
        &format!("Task '{title}' received from {agent_name} via P2P."),
        Some(&json!({ "task_id": task_id, "sender_role": agent_role })),
        "info",
    )
    .await;

    send_ack(state, sender, handover_id, task_id).await;
}

async fn sync_inbound_artifacts(
    state: &AppState,
    pool: &DbPool,
    sender: &str,
    task_id: i64,
    data: &Value,
    workflow_meta: Option<&Value>,
    agent_name: &str,
) {
    let artifacts = data["artifacts"].as_array().into_iter().flatten();
    let local_workflow = match workflow_meta.and_then(|w| w["workflow_uuid"].as_str()) {
        Some(uuid) => sqlx::query_scalar::<_, i64>("SELECT id FROM workspace_workflows WHERE uuid = ? LIMIT 1")
            .bind(uuid)
            .fetch_optional(pool.inner())
            .await
            .ok()
            .flatten(),
        None => None,
    };
    for art in artifacts {
        let hash = art["hash"].as_str().unwrap_or_default();
        if hash.len() != 64 || !hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
            continue;
        }
        // Without the bytes the card would point at nothing; skip until the sender can serve them.
        let Some(node) = &state.p2p_node else { continue };
        if node.blob_get(hash).await.is_none() && node.blob_pull(sender, hash).await.is_err() {
            continue;
        }
        let uuid = art["uuid"].as_str().map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let _ = sqlx::query(
            "INSERT INTO workspace_workflow_artifacts (uuid, workflow_id, workflow_step_id, task_id, name, hash, mime_type, size_bytes, creator_type, creator_name, created_at, updated_at)
             SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, datetime('now'), datetime('now')
             WHERE NOT EXISTS (SELECT 1 FROM workspace_workflow_artifacts WHERE uuid = ?)",
        )
        .bind(&uuid)
        .bind(local_workflow)
        .bind(art["workflow_step_id"].as_str().or_else(|| workflow_meta.and_then(|w| w["step_id"].as_str())))
        .bind(task_id)
        .bind(art["name"].as_str().unwrap_or("artifact"))
        .bind(hash)
        .bind(art["mime_type"].as_str().unwrap_or("application/octet-stream"))
        .bind(art["size_bytes"].as_i64().unwrap_or(0))
        .bind(art["creator_type"].as_str().unwrap_or("agent"))
        .bind(art["creator_name"].as_str().unwrap_or(agent_name))
        .bind(&uuid)
        .execute(pool.inner())
        .await;
    }
}

/// Tells the sender of a workflow handover that its step is done, whichever screen completed the card; at most once.
pub async fn report_step_done(state: &AppState, pool: &DbPool, task_id: i64) {
    let Some(row) = sqlx::query("SELECT title, status, metadata FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(pool.inner())
        .await
        .ok()
        .flatten()
    else {
        return;
    };
    let status: String = row.try_get("status").unwrap_or_default();
    let mut metadata: Value = row
        .try_get::<Option<String>, _>("metadata")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let provenance = &metadata["p2p_provenance"];
    let workflow = &provenance["workflow"];
    let (Some(sender), Some(handover_id)) =
        (provenance["origin_endpoint_id"].as_str(), provenance["handover_id"].as_str())
    else {
        return;
    };
    if status != "done" || !workflow.is_object() || !provenance["step_completed_notified_at"].is_null() {
        return;
    }
    let (sender, handover_id) = (sender.to_string(), handover_id.to_string());
    let payload = json!({
        "handover_id": handover_id,
        "workflow_uuid": workflow["workflow_uuid"].as_str().unwrap_or_default(),
        "step_id": workflow["step_id"].as_str().unwrap_or_default(),
        "step_index": workflow["step_index"].as_i64().unwrap_or(0),
        "role": workflow["role"].as_str().unwrap_or("unknown"),
        "result": [],
        "completed_at": iso_now(),
    });
    let step_id = payload["step_id"].clone();
    if let Err(error) = send(state, &sender, "task_step_completed", &format!("step_done:{handover_id}"), payload).await {
        tracing::warn!(%error, task_id, "step completion not reported to its sender");
        return;
    }
    metadata["p2p_provenance"]["step_completed_notified_at"] = json!(iso_now());
    let _ = sqlx::query("UPDATE workspace_tasks SET metadata = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(metadata.to_string())
        .bind(task_id)
        .execute(pool.inner())
        .await;
    let title: String = row.try_get("title").unwrap_or_default();
    log_activity(
        pool,
        "p2p_handover_step_completed",
        "p2p",
        Some(task_id),
        Some(&handover_id),
        "system",
        "P2P Handover",
        &format!("Task '{title}' reported as done to its sender via P2P."),
        Some(&json!({ "task_id": task_id, "step_id": step_id })),
        "info",
    )
    .await;
}

async fn on_ack(pool: &DbPool, sender: &str, handover_id: &str, data: &Value) {
    let Some(task) = find_delegated(pool, handover_id).await else { return };
    if task.field("recipient_endpoint_id") != Some(sender) || task.settled() {
        return;
    }
    let mut metadata = task.metadata.clone();
    let delegated = &mut metadata["p2p_delegated"];
    delegated["status"] = json!("acknowledged");
    delegated["received_task_id"] = data.get("received_task_id").cloned().unwrap_or(Value::Null);
    delegated["acknowledged_at"] = data.get("received_at").cloned().unwrap_or_else(|| json!(iso_now()));
    settle(pool, &task, &metadata, None).await;
}

/// Takes a refused handover back; never fold this into the ack, because a node without this handler reads any ack as accepted.
async fn on_reject(pool: &DbPool, sender: &str, handover_id: &str, data: &Value) {
    let Some(task) = find_delegated(pool, handover_id).await else { return };
    if task.field("recipient_endpoint_id") != Some(sender) || task.field("status") != Some("dispatched") {
        return;
    }
    let mut metadata = task.metadata.clone();
    let delegated = &mut metadata["p2p_delegated"];
    delegated["status"] = json!("rejected");
    delegated["reject_reason"] = data["reason"]
        .as_str()
        .map(|r| json!(r.chars().take(64).collect::<String>()))
        .unwrap_or(Value::Null);
    delegated["rejected_at"] = json!(iso_now());
    if settle(pool, &task, &metadata, None).await {
        take_back(pool, &task).await;
    }
}

async fn on_step_completed(state: &AppState, pool: &DbPool, sender: &str, handover_id: &str, data: &Value) {
    let workflow_uuid = data["workflow_uuid"].as_str().unwrap_or_default();
    if workflow_uuid.is_empty() || !is_known_contact(state, sender).await {
        return;
    }
    let Some(wf_id) = sqlx::query_scalar::<_, i64>("SELECT id FROM workspace_workflows WHERE uuid = ? LIMIT 1")
        .bind(workflow_uuid)
        .fetch_optional(pool.inner())
        .await
        .ok()
        .flatten()
    else {
        return;
    };
    let Some(wf) = load(pool, wf_id).await.filter(|w| w.status == "active") else { return };

    // Only the node this step was handed to may finish it, and only once: the mailbox is at-least-once.
    let Some(task) = find_delegated(pool, handover_id).await else { return };
    if task.workflow_id != Some(wf.id) || task.field("recipient_endpoint_id") != Some(sender) || task.settled() {
        return;
    }
    let handed_step = task
        .step_id
        .clone()
        .or_else(|| task.metadata["p2p_delegated"]["workflow"]["step_id"].as_str().map(str::to_string));
    let is_current = handed_step.is_some() && handed_step.as_deref() == wf.current().and_then(|s| s["step_id"].as_str());

    let result = data.get("result").cloned().unwrap_or_else(|| json!({}));
    let role = task.metadata["p2p_delegated"]["workflow"]["role"].as_str().unwrap_or("Agent").to_string();
    for art in result["artifacts"].as_array().into_iter().flatten() {
        let hash = art["hash"].as_str().unwrap_or_default();
        if hash.len() != 64 || !hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
            continue;
        }
        if let Some(node) = &state.p2p_node
            && node.blob_get(hash).await.is_none()
            && let Err(error) = node.blob_pull(sender, hash).await
        {
            tracing::debug!(%error, "step artifact not pullable yet");
        }
        let _ = sqlx::query(
            "INSERT INTO workspace_workflow_artifacts (uuid, workflow_id, workflow_step_id, name, hash, mime_type, size_bytes, creator_type, creator_name, created_at, updated_at)
             SELECT ?, ?, ?, ?, ?, ?, ?, 'agent', ?, datetime('now'), datetime('now')
             WHERE NOT EXISTS (SELECT 1 FROM workspace_workflow_artifacts WHERE uuid = ?)",
        )
        .bind(art["uuid"].as_str().map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string()))
        .bind(wf.id)
        .bind(handed_step.as_deref())
        .bind(art["name"].as_str().unwrap_or("step-artifact"))
        .bind(hash)
        .bind(art["mime_type"].as_str().unwrap_or("application/octet-stream"))
        .bind(art["size_bytes"].as_i64().unwrap_or(0))
        .bind(art["creator_name"].as_str().unwrap_or(&role))
        .bind(art["uuid"].as_str().unwrap_or_default())
        .execute(pool.inner())
        .await;
    }

    let mut metadata = task.metadata.clone();
    let delegated = &mut metadata["p2p_delegated"];
    delegated["status"] = json!("completed");
    delegated["completed_at"] = data.get("completed_at").cloned().unwrap_or_else(|| json!(iso_now()));
    delegated["result"] = result.clone();
    if !settle(pool, &task, &metadata, Some("done")).await || !is_current {
        return;
    }
    if mark_step_advanced(pool, wf.id, &result).await == Some(true) {
        dispatch_current_step(state, pool, wf.id).await;
    }
}
