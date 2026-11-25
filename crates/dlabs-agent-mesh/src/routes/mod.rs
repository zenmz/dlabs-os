use crate::audit::AgentAuditLog;
use crate::policy::{ApprovalQueue, ContactOverrides, PrivateProjects, RepoBindings};
use crate::presence::{PresenceService, PresenceState};
use crate::project_ref::ProjectRef;
use crate::schedule::ScheduleSources;
use crate::tasks::TaskInbox;
use crate::threads::AgentThreads;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
pub struct AgentMeshState {
    pub approval_queue: Arc<ApprovalQueue>,
    pub contact_overrides: Arc<ContactOverrides>,
    pub private_projects: Arc<PrivateProjects>,
    pub repo_bindings: Arc<RepoBindings>,
    pub audit_log: Arc<AgentAuditLog>,
    pub threads: Arc<AgentThreads>,
    pub task_inbox: Arc<TaskInbox>,
    pub presence: Arc<PresenceService>,
    pub schedule: Arc<ScheduleSources>,
}

pub fn agent_mesh_router(state: AgentMeshState) -> Router {
    Router::new()
        // Queue
        .route("/api/agent-mesh/queue", get(get_queue))
        .route("/api/agent-mesh/queue/{corr_id}/approve", post(approve_queue))
        .route("/api/agent-mesh/queue/{corr_id}/reject", post(reject_queue))
        // Requests & Overrides & Private & Repo
        .route("/api/agent-mesh/requests", get(get_requests))
        .route("/api/agent-mesh/overrides", get(get_overrides))
        .route("/api/agent-mesh/overrides/{endpoint_id}", put(put_override))
        .route("/api/agent-mesh/private", put(put_private))
        .route(
            "/api/agent-mesh/repo-bindings",
            get(get_repo_bindings)
                .put(confirm_repo_binding)
                .delete(unbind_repo_binding),
        )
        .route("/api/agent-mesh/audit", get(get_audit))
        // Presence & Schedule
        .route("/api/agent-mesh/presence", get(get_presence).put(put_presence))
        .route("/api/agent-mesh/schedule/sources", get(get_schedule_sources))
        .route("/api/agent-mesh/schedule/sources/{id}", get(get_schedule_items))
        // Tasks
        .route("/api/agent-mesh/tasks", get(get_tasks))
        .route("/api/agent-mesh/tasks/outbox", get(get_tasks_outbox))
        .route("/api/agent-mesh/tasks/{id}/accept", post(accept_task))
        .route("/api/agent-mesh/tasks/{id}/reject", post(reject_task))
        .route("/api/agent-mesh/tasks/{id}/handover", post(handover_task))
        // Threads
        .route("/api/agent-mesh/threads", get(get_threads))
        .route("/api/agent-mesh/threads/{id}", get(get_thread))
        .route("/api/agent-mesh/threads/{id}/stop", post(stop_thread))
        .with_state(state)
}

// Queue handlers
async fn get_queue(State(state): State<AgentMeshState>) -> Response {
    let items = state.approval_queue.pending();
    Json(json!({ "items": items })).into_response()
}

#[derive(Debug, Deserialize)]
pub struct SenderPayload {
    pub sender: String,
}

async fn approve_queue(
    State(state): State<AgentMeshState>,
    Path(corr_id): Path<String>,
    Json(payload): Json<SenderPayload>,
) -> Response {
    let now = chrono::Utc::now().timestamp();
    match state.approval_queue.approve(&payload.sender, &corr_id, now) {
        Ok(token) => Json(json!({ "status": "approved", "token": token })).into_response(),
        Err(_) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.not_pending" })),
        )
            .into_response(),
    }
}

async fn reject_queue(
    State(state): State<AgentMeshState>,
    Path(corr_id): Path<String>,
    Json(payload): Json<SenderPayload>,
) -> Response {
    match state.approval_queue.reject(&payload.sender, &corr_id) {
        Ok(_) => Json(json!({ "status": "rejected" })).into_response(),
        Err(_) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.not_pending" })),
        )
            .into_response(),
    }
}

// Requests handler
async fn get_requests() -> Response {
    Json(json!({ "items": [] })).into_response()
}

// Overrides handlers
async fn get_overrides(State(state): State<AgentMeshState>) -> Response {
    let blocked = state.contact_overrides.blocked();
    Json(json!({ "denied": blocked })).into_response()
}

#[derive(Debug, Deserialize)]
pub struct OverridePayload {
    pub deny: bool,
}

async fn put_override(
    State(state): State<AgentMeshState>,
    Path(endpoint_id): Path<String>,
    Json(payload): Json<OverridePayload>,
) -> Response {
    if !ProjectRef::is_endpoint_id(&endpoint_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "agent_mesh.invalid_endpoint" })),
        )
            .into_response();
    }

    if payload.deny {
        state.contact_overrides.deny(&endpoint_id);
    } else {
        state.contact_overrides.clear(&endpoint_id);
    }

    Json(json!({
        "endpoint_id": endpoint_id,
        "deny": state.contact_overrides.is_blocked(&endpoint_id)
    }))
    .into_response()
}

// Private project handlers
#[derive(Debug, Deserialize)]
pub struct PrivatePayload {
    pub project_ref: ProjectRef,
    pub private: bool,
}

async fn put_private(
    State(state): State<AgentMeshState>,
    Json(payload): Json<PrivatePayload>,
) -> Response {
    state
        .private_projects
        .set(&payload.project_ref, payload.private);
    Json(json!({
        "project_ref": payload.project_ref,
        "private": state.private_projects.is_private(&payload.project_ref)
    }))
    .into_response()
}

// Repo bindings handlers
async fn get_repo_bindings(State(state): State<AgentMeshState>) -> Response {
    let items = state.repo_bindings.overview();
    Json(json!({ "items": items })).into_response()
}

#[derive(Debug, Deserialize)]
pub struct ConfirmRepoPayload {
    pub project_ref: ProjectRef,
    pub path: String,
}

async fn confirm_repo_binding(
    State(state): State<AgentMeshState>,
    Json(payload): Json<ConfirmRepoPayload>,
) -> Response {
    state
        .repo_bindings
        .confirm(&payload.project_ref, &payload.path);
    Json(json!({
        "project_ref": payload.project_ref,
        "bound": payload.path
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct UnbindRepoPayload {
    pub project_ref: ProjectRef,
}

async fn unbind_repo_binding(
    State(state): State<AgentMeshState>,
    Json(payload): Json<UnbindRepoPayload>,
) -> Response {
    state.repo_bindings.unbind(&payload.project_ref);
    Json(json!({
        "project_ref": payload.project_ref,
        "bound": null
    }))
    .into_response()
}

// Audit handlers
async fn get_audit(
    State(state): State<AgentMeshState>,
    Query(filters): Query<HashMap<String, String>>,
) -> Response {
    let items = state.audit_log.recent(filters, 200);
    Json(json!({ "items": items })).into_response()
}

// Presence handlers
async fn get_presence(State(state): State<AgentMeshState>) -> Response {
    let now = chrono::Utc::now().timestamp();
    let current = state.presence.current(now);
    let manual = state.presence.manual(now);
    let calendar = state.presence.calendar_block(now);

    Json(json!({
        "presence": current.as_str(),
        "manual": manual,
        "calendar": calendar
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct UpdatePresencePayload {
    pub status: Option<String>,
    pub until: Option<i64>,
}

async fn put_presence(
    State(state): State<AgentMeshState>,
    Json(payload): Json<UpdatePresencePayload>,
) -> Response {
    if let Some(status_str) = payload.status {
        let pstate = match PresenceState::from_str_lossy(&status_str) {
            Some(s) => s,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "agent_mesh.invalid_presence" })),
                )
                    .into_response();
            }
        };
        state.presence.set_manual(pstate, payload.until);
    } else {
        state.presence.clear_manual();
    }

    get_presence(State(state)).await
}

// Schedule handlers
async fn get_schedule_sources(State(state): State<AgentMeshState>) -> Response {
    let items = state.schedule.list();
    Json(json!({ "items": items })).into_response()
}

#[derive(Debug, Deserialize)]
pub struct ScheduleQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

async fn get_schedule_items(
    State(state): State<AgentMeshState>,
    Path(id): Path<String>,
    Query(query): Query<ScheduleQuery>,
) -> Response {
    let from = query.from.unwrap_or_default();
    let to = query.to.unwrap_or_default();
    let items = state.schedule.items_from(&id, &from, &to);
    Json(json!({ "items": items })).into_response()
}

// Task handlers
async fn get_tasks(State(state): State<AgentMeshState>) -> Response {
    let items = state.task_inbox.list_inbox();
    Json(json!({ "items": items })).into_response()
}

async fn get_tasks_outbox(State(state): State<AgentMeshState>) -> Response {
    let items = state.task_inbox.list_outbox();
    Json(json!({ "items": items })).into_response()
}

async fn accept_task(State(state): State<AgentMeshState>, Path(id): Path<i64>) -> Response {
    let now = chrono::Utc::now().timestamp();
    if state.task_inbox.accept(id, now) {
        Json(json!({ "id": id, "state": "accepted" })).into_response()
    } else {
        (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.not_pending" })),
        )
            .into_response()
    }
}

async fn reject_task(State(state): State<AgentMeshState>, Path(id): Path<i64>) -> Response {
    let now = chrono::Utc::now().timestamp();
    if state.task_inbox.reject(id, now) {
        Json(json!({ "id": id, "state": "rejected" })).into_response()
    } else {
        (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.not_pending" })),
        )
            .into_response()
    }
}

#[derive(Debug, Deserialize)]
pub struct HandoverPayload {
    pub confirm: bool,
}

async fn handover_task(
    State(state): State<AgentMeshState>,
    Path(id): Path<i64>,
    Json(payload): Json<HandoverPayload>,
) -> Response {
    let now = chrono::Utc::now().timestamp();
    if state.task_inbox.decide_handover(id, payload.confirm, now) {
        Json(json!({ "id": id, "confirmed": payload.confirm })).into_response()
    } else {
        (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.not_pending" })),
        )
            .into_response()
    }
}

// Thread handlers
#[derive(Debug, Deserialize)]
pub struct ThreadQuery {
    pub state: Option<String>,
}

async fn get_threads(
    State(state): State<AgentMeshState>,
    Query(query): Query<ThreadQuery>,
) -> Response {
    let items = state.threads.list(query.state.as_deref());
    Json(json!({ "items": items })).into_response()
}

async fn get_thread(State(state): State<AgentMeshState>, Path(id): Path<i64>) -> Response {
    let thread = match state.threads.get(id) {
        Some(t) => t,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "agent_mesh.thread_not_found" })),
            )
                .into_response();
        }
    };
    let turns = state.threads.turns(id);
    Json(json!({
        "thread": thread,
        "turns": turns
    }))
    .into_response()
}

async fn stop_thread(State(state): State<AgentMeshState>, Path(id): Path<i64>) -> Response {
    if state.threads.stop(id) {
        Json(json!({ "id": id, "state": "closed", "close_reason": "stopped" })).into_response()
    } else {
        (
            StatusCode::CONFLICT,
            Json(json!({ "error": "agent_mesh.thread_not_live" })),
        )
            .into_response()
    }
}
