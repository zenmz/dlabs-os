//! Agent mesh wiring: boots `dlabs-agent-mesh` on the core database and the embedded P2P node, serves the owner API
//! (`/api/agent-mesh/*`), routes inbound mesh frames, and gives packages the mesh through the SDK (`agents.mesh`).

use crate::locale::ResolvedLocale;
use crate::router::AppState;
use crate::sdk::{api_error, body_object, locale_of, validation_error};
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, post, put};
use axum::{Extension, Json, Router};
use dlabs_agent_mesh::{AgentCall, AgentMesh, AuditEntry, Caller, HandlerError, HandlerOutput, MeshConfig, MeshNode, PolicyRequest, ProjectRef, RefusalReason, ScopedCall, untrusted_line, validate_date_range};
use dlabs_mcp::{DEFAULT_PROTOCOL_VERSION, INVALID_PARAMS, Implementation, InitializeResult, JsonRpcRequest, JsonRpcResponse, PARSE_ERROR, ToolCallResult, ToolDefinition, ToolsListResult};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

type Locale = Option<Extension<ResolvedLocale>>;

/// The embedded P2P node and realtime server as the mesh sees them.
pub struct P2pMeshNode {
    node: Option<Arc<dlabs_p2p::P2pHandle>>,
    p2p: Arc<dlabs_core::P2pService>,
    broadcaster: Option<Arc<dlabs_realtime::Broadcaster>>,
}

impl std::fmt::Debug for P2pMeshNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("P2pMeshNode").field("running", &self.node.is_some()).finish()
    }
}

impl P2pMeshNode {
    #[must_use]
    pub fn for_state(state: &AppState) -> Self {
        Self { node: state.p2p_node.clone(), p2p: state.p2p_service(), broadcaster: state.broadcaster.clone() }
    }
}

#[async_trait::async_trait]
impl MeshNode for P2pMeshNode {
    fn endpoint_id(&self) -> String {
        match &self.node {
            Some(node) => node.endpoint_id().to_string(),
            None => self.p2p.endpoint_id(),
        }
    }

    async fn send(&self, to: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String> {
        let node = self.node.as_ref().ok_or("The P2P node is not running.")?;
        node.mailbox_send(to, app, msg_type, id, &payload.to_string()).await.map(|_| ()).map_err(|e| e.to_string())
    }

    async fn contacts(&self) -> Result<Vec<String>, String> {
        let list: Vec<Value> = match &self.node {
            Some(node) => node.contact_list(true).await,
            None => self.p2p.list_contacts(true).into_iter().filter_map(|c| serde_json::to_value(c).ok()).collect(),
        };
        Ok(list.iter().filter_map(|c| c["endpoint_id"].as_str().map(str::to_string)).collect())
    }

    async fn broadcast(&self, channel: &str, event: &str, data: &Value) {
        if let Some(broadcaster) = &self.broadcaster {
            broadcaster.broadcast(channel, event, data, None).await;
        }
    }
}

/// Boots the mesh on the state's database with `node`, starts its sweeper, and installs it with the legacy handover gate.
/// Without a database the state is returned unchanged.
pub async fn attach(state: AppState, node: Arc<dyn MeshNode>, config: MeshConfig) -> AppState {
    let Some(pool) = state.pool().await else { return state };
    match AgentMesh::boot(pool, node, config).await {
        Ok(mesh) => {
            drop(mesh.spawn_sweeper());
            if let Err(error) = mesh.set_scoped_mcp_url(&format!("http://127.0.0.1:{}/mcp/agent", state.config.ports.core)) {
                tracing::warn!(%error, "agent mesh: invalid scoped mcp url");
            }
            let app_key = state.config.secrets.app_key.clone().or_else(|| std::env::var("APP_KEY").ok());
            if let Some(key) = app_key.as_deref().filter(|key| !key.is_empty()) {
                let previous = state.config.secrets.app_previous_keys.clone().or_else(|| std::env::var("APP_PREVIOUS_KEYS").ok());
                if let Err(error) = mesh.set_encrypter(key, previous.as_deref()) {
                    tracing::warn!(%error, "agent mesh: scoped tokens stay bound to this process");
                }
            }
            let base = format!("http://127.0.0.1:{}", state.config.ports.ai_chat);
            let answerer = crate::agent_mesh_runtime::RuntimeAnswerer {
                base,
                core_port: state.config.ports.core,
                ai_config: state.ai_config_service(),
                mesh: Arc::downgrade(&mesh),
            };
            mesh.set_answerer(Arc::new(answerer));
            crate::agent_mesh_runtime::register_packages(&state, &mesh).await;
            let gate = mesh.handover_gate();
            state.with_agent_mesh(mesh).with_handover_gate(gate)
        }
        Err(error) => {
            tracing::error!(%error, "agent mesh not started");
            state
        }
    }
}

/// `attach` with the embedded node and the upstream environment switches; called once at startup.
pub async fn start(state: AppState) -> AppState {
    let node: Arc<dyn MeshNode> = Arc::new(P2pMeshNode::for_state(&state));
    attach(state, node, MeshConfig::from_env()).await
}

/// Mailbox apps whose un-acked inbox entries the mesh consumes.
#[must_use]
pub fn mailbox_apps() -> [&'static str; 3] {
    dlabs_agent_mesh::frames::APPS
}

/// Delivers one inbound mailbox frame to the mesh; an error leaves the frame un-acked so it is replayed.
///
/// # Errors
/// Database failures and an unreadable contact directory.
pub async fn handle_inbound(state: &AppState, frame: &Value) -> Result<(), String> {
    match &state.agent_mesh {
        Some(mesh) => mesh.handle_frame(frame).await.map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// A workspace card changed status: when it is the core card of a peer's task, report it to the assigner (`ReportCoreTodoStatus`).
pub async fn report_card_status(state: &AppState, pool: &dlabs_db::DbPool, card_id: i64, status: &str) {
    let Some(mesh) = &state.agent_mesh else { return };
    let inbox_id: Option<Option<i64>> =
        sqlx::query_scalar("SELECT json_extract(metadata, '$.p2p_task_inbox_id') FROM workspace_tasks WHERE id = ? AND json_valid(metadata)")
            .bind(card_id)
            .fetch_optional(pool.inner())
            .await
            .ok()
            .flatten();
    let Some(inbox_id) = inbox_id.flatten() else { return };
    if let Err(error) = mesh.task_card_status_changed(inbox_id, status).await {
        tracing::warn!(%error, "agent mesh: task status not reported");
    }
}

/// `/api/agent-mesh/*`, the owner API of the assistant UI, DCalendar and DCode.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/agent-mesh/queue", get(queue))
        .route("/api/agent-mesh/queue/{corr_id}/approve", post(approve))
        .route("/api/agent-mesh/queue/{corr_id}/reject", post(reject))
        .route("/api/agent-mesh/audit", get(audit))
        .route("/api/agent-mesh/requests", get(requests))
        .route("/api/agent-mesh/overrides", get(overrides))
        .route("/api/agent-mesh/overrides/{endpoint_id}", put(override_contact))
        .route("/api/agent-mesh/private", put(private_project))
        .route("/api/agent-mesh/repo-bindings", get(repo_bindings).put(confirm_repo).delete(unbind_repo))
        .route("/api/agent-mesh/presence", get(show_presence).put(update_presence))
        .route("/api/agent-mesh/schedule/sources", get(schedule_sources))
        .route("/api/agent-mesh/schedule/sources/{id}", get(schedule_items))
        .route("/api/agent-mesh/tasks", get(tasks_inbox))
        .route("/api/agent-mesh/tasks/outbox", get(tasks_outbox))
        .route("/api/agent-mesh/tasks/{id}/accept", post(accept_task))
        .route("/api/agent-mesh/tasks/{id}/reject", post(reject_task))
        .route("/api/agent-mesh/tasks/{id}/handover", post(handover_task))
        .route("/api/agent-mesh/threads", get(threads))
        .route("/api/agent-mesh/threads/{id}", get(show_thread))
        .route("/api/agent-mesh/threads/{id}/stop", post(stop_thread))
        .route("/mcp/agent", post(agent_mcp_endpoint).route_layer(axum::middleware::from_fn(loopback_only)))
}

/// The package SDK under `/api/sdk/v1/agent-mesh`, each route wrapped by `gate` (the `agents.mesh` capability check).
pub fn sdk_routes(gate: impl Fn(MethodRouter<AppState>) -> MethodRouter<AppState>) -> Router<AppState> {
    Router::new()
        .route("/agent-mesh/status", gate(get(sdk_status)))
        .route("/agent-mesh/shared-projects/{endpoint_id}", gate(get(sdk_shared_projects)))
        .route("/agent-mesh/preflight", gate(post(sdk_preflight)))
        .route("/agent-mesh/decide", gate(post(sdk_decide)))
        .route("/agent-mesh/invoke", gate(post(sdk_invoke)))
        .route("/agent-mesh/audit", gate(post(sdk_audit)))
        .route("/agent-mesh/cards", gate(get(sdk_cards)))
        .route("/agent-mesh/capability/{id}", gate(get(sdk_capability)))
        .route("/agent-mesh/rosters", gate(get(sdk_rosters)))
        .route("/agent-mesh/member", gate(post(sdk_member)))
        .route("/agent-mesh/peer-cards/{endpoint_id}", gate(get(sdk_peer_cards)))
        .route("/agent-mesh/outbound", gate(get(sdk_outbound)))
        .route("/agent-mesh/ask", gate(post(sdk_ask)))
        .route("/agent-mesh/action", gate(post(sdk_action)))
        .route("/agent-mesh/threads", gate(post(sdk_thread_open)))
        .route("/agent-mesh/threads/{id}", gate(get(sdk_thread)))
        .route("/agent-mesh/threads/{id}/stop", gate(post(sdk_thread_stop)))
        .route("/agent-mesh/threads/{id}/ask", gate(post(sdk_thread_ask)))
        .route("/agent-mesh/threads/{id}/ask-opener", gate(post(sdk_thread_ask_opener)))
        .route("/agent-mesh/legacy-ask", gate(post(sdk_legacy_ask)))
        .route("/agent-mesh/legacy-gate", gate(post(sdk_legacy_gate)))
        .route("/agent-mesh/legacy-reply", gate(post(sdk_legacy_reply)))
        .route("/agent-mesh/complete", gate(post(sdk_complete)))
        .route("/agent-mesh/inbound-live", gate(post(sdk_inbound_live)))
        .route("/agent-mesh/tasks/report", gate(post(sdk_task_report)))
        .route("/agent-mesh/tasks/{id}/link", gate(post(sdk_task_link)))
}

fn unavailable() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "message": "Agent mesh unavailable." }))).into_response()
}

fn failed(error: &dlabs_agent_mesh::AgentMeshError) -> Response {
    tracing::error!(%error, "agent mesh request failed");
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": "Server Error" }))).into_response()
}

fn error(state: &AppState, locale: &Locale, key: &str, status: StatusCode) -> Response {
    api_error(state, locale_of(locale.as_ref()), status, key, [])
}

/// Laravel `$request->boolean()`.
fn boolean(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        Some(Value::String(s)) => matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"),
        _ => false,
    }
}

fn endpoint(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).filter(|v| ProjectRef::is_endpoint_id(v)).map(str::to_string)
}

fn json_ok<T: serde::Serialize>(value: T) -> Response {
    Json(value).into_response()
}

macro_rules! mesh {
    ($state:expr) => {
        match $state.agent_mesh.clone() {
            Some(mesh) => mesh,
            None => return unavailable(),
        }
    };
}

macro_rules! tryr {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return failed(&e),
        }
    };
}

async fn queue(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": tryr!(mesh.queue_pending().await) }))
}

async fn approve(State(state): State<AppState>, locale: Locale, Path(corr_id): Path<String>, body: Bytes) -> Response {
    decide_queue(state, locale, corr_id, body, true).await
}

async fn reject(State(state): State<AppState>, locale: Locale, Path(corr_id): Path<String>, body: Bytes) -> Response {
    decide_queue(state, locale, corr_id, body, false).await
}

async fn decide_queue(state: AppState, locale: Locale, corr_id: String, body: Bytes, approve: bool) -> Response {
    let mesh = mesh!(state);
    let Some(sender) = endpoint(body_object(&body).get("sender")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let outcome = if approve { tryr!(mesh.approve(&sender, &corr_id).await) } else { tryr!(mesh.reject(&sender, &corr_id).await) };
    if outcome.status == "not_pending" {
        return error(&state, &locale, "agent_mesh.not_pending", StatusCode::CONFLICT);
    }
    json_ok(outcome.to_value())
}

fn limit(query: &HashMap<String, String>, default: i64, max: i64) -> i64 {
    query.get("limit").map_or(default, |l| l.trim().parse::<i64>().unwrap_or(0)).clamp(1, max)
}

async fn requests(State(state): State<AppState>, locale: Locale, Query(query): Query<HashMap<String, String>>) -> Response {
    let mesh = mesh!(state);
    let items = tryr!(mesh.outbound_requests(limit(&query, 100, 200), query.get("thread_id").map(String::as_str), query.get("before_id").map(String::as_str)).await);
    match items {
        Some(items) => json_ok(json!({ "items": items })),
        None => error(&state, &locale, "agent_mesh.unknown_cursor", StatusCode::UNPROCESSABLE_ENTITY),
    }
}

async fn overrides(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "denied": tryr!(mesh.blocked().await) }))
}

async fn audit(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> Response {
    let mesh = mesh!(state);
    let filters: HashMap<String, String> =
        query.iter().filter(|(k, _)| matches!(k.as_str(), "sender" | "capability" | "decision" | "thread_id")).map(|(k, v)| (k.clone(), v.clone())).collect();
    json_ok(json!({ "items": tryr!(mesh.audit_recent(&filters, limit(&query, 200, 500)).await) }))
}

async fn override_contact(State(state): State<AppState>, locale: Locale, Path(endpoint_id): Path<String>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    if !ProjectRef::is_endpoint_id(&endpoint_id) {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    }
    if boolean(body_object(&body).get("deny")) {
        tryr!(mesh.deny_contact(&endpoint_id).await);
    } else {
        tryr!(mesh.clear_contact(&endpoint_id).await);
    }
    json_ok(json!({ "endpoint_id": endpoint_id, "deny": mesh.is_blocked(&endpoint_id) }))
}

fn project_of(body: &Map<String, Value>) -> Option<ProjectRef> {
    body.get("project_ref").and_then(ProjectRef::try_from_value)
}

async fn private_project(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(project) = project_of(&body) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    tryr!(mesh.set_private(&project, boolean(body.get("private"))).await);
    json_ok(json!({ "project_ref": project.to_value(), "private": tryr!(mesh.is_private(&project).await) }))
}

async fn repo_bindings(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": tryr!(mesh.repo_overview().await) }))
}

async fn confirm_repo(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(project) = project_of(&body) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let Some(path) = body.get("path").and_then(Value::as_str).filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir()) else {
        return error(&state, &locale, "agent_mesh.invalid_path", StatusCode::UNPROCESSABLE_ENTITY);
    };
    if mesh.repo_confirm(&project, path).await.is_err() {
        return error(&state, &locale, "agent_mesh.invalid_path", StatusCode::UNPROCESSABLE_ENTITY);
    }
    json_ok(json!({ "project_ref": project.to_value(), "bound": tryr!(mesh.repo_bound(&project).await) }))
}

async fn unbind_repo(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let Some(project) = project_of(&body_object(&body)) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    tryr!(mesh.repo_unbind(&project).await);
    json_ok(json!({ "project_ref": project.to_value(), "bound": null }))
}

async fn show_presence(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(tryr!(mesh.presence_view().await))
}

async fn update_presence(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let status = body.get("status").filter(|s| !s.is_null());
    let Some(status) = status else {
        tryr!(mesh.presence_clear_manual().await);
        return json_ok(tryr!(mesh.presence_view().await));
    };
    let until = match body.get("until") {
        Some(Value::String(s)) if !s.is_empty() => match dlabs_agent_mesh::presence::parse_time(s) {
            Some(at) => Some(at),
            None => return error(&state, &locale, "agent_mesh.invalid_time", StatusCode::UNPROCESSABLE_ENTITY),
        },
        _ => None,
    };
    let Some(status) = status.as_str().filter(|s| dlabs_agent_mesh::presence::STATES.contains(s)) else {
        return error(&state, &locale, "agent_mesh.invalid_presence", StatusCode::UNPROCESSABLE_ENTITY);
    };
    tryr!(mesh.presence_set_manual(status, until).await);
    json_ok(tryr!(mesh.presence_view().await))
}

async fn schedule_sources(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": mesh.schedule.list() }))
}

async fn schedule_items(State(state): State<AppState>, locale: Locale, Path(id): Path<String>, Query(query): Query<HashMap<String, String>>) -> Response {
    let mesh = mesh!(state);
    let (Some(from), Some(to)) = (query.get("from"), query.get("to")) else {
        return error(&state, &locale, "agent_mesh.invalid_time", StatusCode::UNPROCESSABLE_ENTITY);
    };
    json_ok(mesh.schedule.items_from(&id, from, to).await)
}

async fn tasks_inbox(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": tryr!(mesh.tasks_inbox().await) }))
}

async fn tasks_outbox(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": tryr!(mesh.tasks_outbox().await) }))
}

fn numeric(id: &str) -> Option<i64> {
    id.bytes().all(|b| b.is_ascii_digit()).then(|| id.parse().ok()).flatten()
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found" }))).into_response()
}

async fn accept_task(State(state): State<AppState>, locale: Locale, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    match tryr!(mesh.task_accept(id).await) {
        Some(task_state) => json_ok(json!({ "id": id, "state": task_state })),
        None => error(&state, &locale, "agent_mesh.not_pending", StatusCode::CONFLICT),
    }
}

async fn reject_task(State(state): State<AppState>, locale: Locale, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    match tryr!(mesh.task_reject(id, RefusalReason::OwnerRejected).await) {
        Some(task_state) => json_ok(json!({ "id": id, "state": task_state })),
        None => error(&state, &locale, "agent_mesh.not_pending", StatusCode::CONFLICT),
    }
}

async fn handover_task(State(state): State<AppState>, locale: Locale, Path(id): Path<String>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    match tryr!(mesh.task_decide_handover(id, boolean(body_object(&body).get("confirm"))).await) {
        Some(assigner) => json_ok(json!({ "id": id, "assigner": assigner })),
        None => error(&state, &locale, "agent_mesh.not_pending", StatusCode::CONFLICT),
    }
}

async fn threads(State(state): State<AppState>, Query(query): Query<HashMap<String, String>>) -> Response {
    let mesh = mesh!(state);
    json_ok(json!({ "items": tryr!(mesh.threads_list(query.get("state").map(String::as_str)).await) }))
}

async fn show_thread(State(state): State<AppState>, locale: Locale, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    match tryr!(mesh.thread_show(id).await) {
        Some(thread) => json_ok(thread),
        None => error(&state, &locale, "agent_mesh.thread_not_found", StatusCode::NOT_FOUND),
    }
}

async fn stop_thread(State(state): State<AppState>, locale: Locale, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    if tryr!(mesh.thread_stop(id).await) {
        json_ok(json!({ "id": id, "state": "closed", "close_reason": "stopped" }))
    } else {
        error(&state, &locale, "agent_mesh.thread_not_live", StatusCode::CONFLICT)
    }
}

// ---- package SDK (`/api/sdk/v1/agent-mesh/*`, capability `agents.mesh`) ----

/// Whether the mesh answers peers at all (`agent_mesh.enabled`).
pub async fn sdk_status(State(state): State<AppState>) -> Response {
    json_ok(json!({ "enabled": state.agent_mesh.as_ref().is_some_and(|m| m.enabled()) }))
}

/// `[{project_ref, title}]` this node shares with the endpoint.
pub async fn sdk_shared_projects(State(state): State<AppState>, locale: Locale, Path(endpoint_id): Path<String>) -> Response {
    let mesh = mesh!(state);
    if !ProjectRef::is_endpoint_id(&endpoint_id) {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut items = Vec::new();
    for project in tryr!(mesh.shared_projects(&endpoint_id).await) {
        let title = tryr!(mesh.roster_find(&project).await).map(|r| r.title).unwrap_or_default();
        items.push(json!({ "project_ref": project.to_value(), "title": title }));
    }
    json_ok(json!({ "items": items }))
}

/// The first checks for a request from `sender` (counts toward its per-minute limit): `{reason}`.
pub async fn sdk_preflight(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let Some(sender) = endpoint(body_object(&body).get("sender")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    json_ok(json!({ "reason": mesh.preflight(&sender).map(RefusalReason::as_str) }))
}

/// The policy decision for `{sender, kind, project_ref, capability, args}`: `{outcome, reason, repo_path}`.
pub async fn sdk_decide(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(sender) = endpoint(body.get("sender")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let Some(project) = project_of(&body) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let kind = body.get("kind").and_then(Value::as_str).filter(|k| matches!(*k, "ask" | "action" | "assign")).unwrap_or("ask");
    let capability = body.get("capability").and_then(Value::as_str).unwrap_or_default();
    let args = body.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    let request = PolicyRequest::new(&sender, kind, project, capability).with_args(args);
    json_ok(tryr!(mesh.decide(&request).await).to_value())
}

/// Runs a capability on this node as the owner: the `AgentResult` (`status`, `corr_id`, `result`, `reason`).
pub async fn sdk_invoke(State(state): State<AppState>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let capability = body.get("capability").and_then(Value::as_str).unwrap_or_default();
    let args = body.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    let question = body.get("question").and_then(Value::as_str).map(str::to_string);
    match tryr!(mesh.registry.invoke(mesh.pool(), capability, args, Caller::owner(), None, question).await) {
        Ok(result) => json_ok(result.to_value()),
        Err(_) => json_ok(json!({ "status": "unavailable", "corr_id": null, "result": null, "reason": null })),
    }
}

/// Records one audit entry `{sender, kind, decision, project?, summary?, reason?, capability?}`: `{id}`.
pub async fn sdk_audit(State(state): State<AppState>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let text = |k: &str| body.get(k).and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_string);
    let (Some(sender), Some(kind), Some(decision)) = (text("sender"), text("kind"), text("decision")) else {
        let missing = ["sender", "kind", "decision"].into_iter().filter(|f| text(f).is_none());
        return validation_error(missing.map(|f| (f.to_string(), format!("The {f} field is required."))).collect());
    };
    let entry = AuditEntry {
        project: body.get("project").and_then(ProjectRef::try_from_value),
        summary: text("summary"),
        reason: text("reason"),
        capability: text("capability"),
        ..AuditEntry::new(&sender, &kind, &decision)
    };
    json_ok(json!({ "id": tryr!(mesh.audit_record(entry).await) }))
}

fn capability_json(cap: &dlabs_agent_mesh::Capability, agent: &str, label: &str) -> Value {
    json!({
        "id": cap.id, "agent": agent, "label": label, "mode": cap.mode.as_str(), "model": cap.model, "owner_only": cap.owner_only,
        "description": cap.description, "input_schema": cap.input_schema, "peer_content": cap.peer_content,
    })
}

/// Every capability registered on this node: `{local, self_endpoint_id}`.
pub async fn sdk_cards(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    let local: Vec<Value> =
        mesh.registry.cards().iter().flat_map(|card| card.capabilities.iter().map(|c| capability_json(c, &card.agent, &card.label))).collect();
    json_ok(json!({ "local": local, "self_endpoint_id": mesh.self_id() }))
}

/// One local capability: `{capability}` or `{capability: null}`.
pub async fn sdk_capability(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let found = mesh.registry.cards().into_iter().find_map(|card| {
        card.capabilities.iter().find(|c| c.id == id).map(|c| capability_json(c, &card.agent, &card.label))
    });
    json_ok(json!({ "capability": found }))
}

/// Every project roster on this node: `{items: [{uid, provider, title, creator, project_ref, repo_hint, members}]}`.
pub async fn sdk_rosters(State(state): State<AppState>) -> Response {
    let mesh = mesh!(state);
    let items: Vec<Value> = tryr!(mesh.rosters().await)
        .into_iter()
        .map(|r| {
            json!({
                "uid": r.project.uid, "provider": r.project.provider, "title": r.title, "creator": r.project.creator,
                "project_ref": r.project.to_value(), "repo_hint": r.repo_hint, "members": r.members,
            })
        })
        .collect();
    json_ok(json!({ "items": items }))
}

/// `{member}` for `{endpoint_id, project_ref}` (the creator always is).
pub async fn sdk_member(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(endpoint_id) = endpoint(body.get("endpoint_id")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let Some(project) = project_of(&body) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    json_ok(json!({ "member": tryr!(mesh.is_member(&endpoint_id, &project).await) }))
}

/// Cards a peer announced: `{cards: {agent: [{id, mode, model, async_max_minutes?}]}}`.
pub async fn sdk_peer_cards(State(state): State<AppState>, locale: Locale, Path(endpoint_id): Path<String>) -> Response {
    let mesh = mesh!(state);
    if !ProjectRef::is_endpoint_id(&endpoint_id) {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    }
    json_ok(json!({ "cards": tryr!(mesh.peer_cards_of(&endpoint_id).await) }))
}

/// Requests this node sent: `?corr_ids[]=..` (up to 50) or the latest `?limit=` (default 20): `{items}`.
pub async fn sdk_outbound(State(state): State<AppState>, axum::extract::RawQuery(query): axum::extract::RawQuery) -> Response {
    let mesh = mesh!(state);
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()).into_owned().collect();
    let ids: Vec<String> = pairs.iter().filter(|(k, _)| k == "corr_ids[]" || k == "corr_ids").map(|(_, v)| v.clone()).collect();
    let limit = pairs.iter().find(|(k, _)| k == "limit").and_then(|(_, v)| v.parse().ok()).unwrap_or(20);
    json_ok(json!({ "items": tryr!(mesh.outbound_by_ids(&ids, limit).await) }))
}

/// `{thread, turns}` by local id.
pub async fn sdk_thread(State(state): State<AppState>, locale: Locale, Path(id): Path<String>) -> Response {
    show_thread(State(state), locale, Path(id)).await
}

/// `{stopped}` by local id.
pub async fn sdk_thread_stop(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return json_ok(json!({ "stopped": false })) };
    json_ok(json!({ "stopped": tryr!(mesh.thread_stop(id).await) }))
}

fn sent(result: &dlabs_agent_mesh::AgentResult) -> Response {
    json_ok(json!({ "status": result.status, "corr_id": result.corr_id, "reason": result.reason.map(RefusalReason::as_str), "result": result.result }))
}

/// A rejected request with the domain's own message (no catalog key for it).
fn invalid(message: &str) -> Response {
    let body = json!({ "message": message, "key": "agent_mesh.invalid_request", "params": [] });
    (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response()
}

type PeerRequest = (String, String, ProjectRef, Map<String, Value>);

fn peer_request(state: &AppState, locale: &Locale, body: &Map<String, Value>) -> Result<PeerRequest, Box<Response>> {
    let peer = endpoint(body.get("peer")).ok_or_else(|| Box::new(error(state, locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY)))?;
    let project = project_of(body).ok_or_else(|| Box::new(error(state, locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY)))?;
    let capability = body.get("capability").and_then(Value::as_str).unwrap_or_default().to_string();
    let args = body.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    Ok((peer, capability, project, args))
}

/// Asks a peer's read capability `{peer, capability, project_ref, question, args}`: `{status, corr_id, reason}`.
pub async fn sdk_ask(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let (peer, capability, project, args) = match peer_request(&state, &locale, &body) {
        Ok(parts) => parts,
        Err(response) => return *response,
    };
    let question = body.get("question").and_then(Value::as_str).unwrap_or_default();
    sent(&tryr!(mesh.client_ask(&peer, &capability, &project, question, args, None).await))
}

/// Requests a peer's action `{peer, capability, project_ref, args, thread_id?, corr_id?}`: `{status, corr_id, reason}`.
pub async fn sdk_action(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let (peer, capability, project, args) = match peer_request(&state, &locale, &body) {
        Ok(parts) => parts,
        Err(response) => return *response,
    };
    let thread_id = body.get("thread_id").and_then(Value::as_str);
    let corr_id = body.get("corr_id").and_then(Value::as_str);
    match mesh.client_request_action(&peer, &capability, &project, args, thread_id, corr_id).await {
        Ok(result) => sent(&result),
        Err(dlabs_agent_mesh::AgentMeshError::Invalid(message)) => invalid(&message),
        Err(e) => failed(&e),
    }
}

/// Opens a thread `{project_ref, participants, topic, caps, materials_ref?}`: `{id, thread_id, state}`.
pub async fn sdk_thread_open(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(project) = project_of(&body) else {
        return error(&state, &locale, "agent_mesh.invalid_project", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let topic = body.get("topic").and_then(Value::as_str).unwrap_or_default();
    let participants = body.get("participants").cloned().unwrap_or(Value::Null);
    let caps = body.get("caps").cloned().unwrap_or(Value::Null);
    match mesh.thread_open(&project, &participants, topic, &caps, body.get("materials_ref").and_then(Value::as_str)).await {
        Ok(thread) => json_ok(json!({ "id": thread.id, "thread_id": thread.thread_id, "state": thread.state })),
        Err(dlabs_agent_mesh::AgentMeshError::Invalid(message)) => invalid(&message),
        Err(e) => failed(&e),
    }
}

/// The opener's next turn in thread `{id}` (the uuid `thread_id`) `{peer, capability, question, args?}`: `{status, corr_id, reason}`.
pub async fn sdk_thread_ask(State(state): State<AppState>, locale: Locale, Path(id): Path<String>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(peer) = endpoint(body.get("peer")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let capability = body.get("capability").and_then(Value::as_str).unwrap_or_default();
    let question = body.get("question").and_then(Value::as_str).unwrap_or_default();
    let args = body.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    sent(&tryr!(mesh.thread_ask(&id, &peer, capability, question, args).await))
}

/// A participant asks the opener back (`thread.ask`) in the thread with local id `{id}` `{question, args?}`.
pub async fn sdk_thread_ask_opener(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(id) = numeric(&id) else { return not_found() };
    let question = body.get("question").and_then(Value::as_str).unwrap_or_default();
    let args = body.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    sent(&tryr!(mesh.thread_ask_opener(id, question, args).await))
}

/// Legacy `dagent/query` to a contact, waiting up to `timeout_s` (default 25, max 120) for its reply: `{answer}`.
pub async fn sdk_legacy_ask(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(peer) = endpoint(body.get("endpoint_id")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let question = body.get("question").and_then(Value::as_str).unwrap_or_default();
    let timeout = body.get("timeout_s").and_then(Value::as_u64).unwrap_or(25).clamp(1, 120);
    json_ok(json!({ "answer": mesh.legacy_ask(&peer, question, std::time::Duration::from_secs(timeout)).await }))
}

/// The gate of an inbound legacy `dagent/query` `{sender, message_id}`: `{reason}`, null to answer it; a refusal is audited.
pub async fn sdk_legacy_gate(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(sender) = endpoint(body.get("sender")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let reason = tryr!(mesh.legacy_query_gate(&sender, body.get("message_id").and_then(Value::as_str)).await);
    json_ok(json!({ "reason": reason.map(RefusalReason::as_str) }))
}

/// Answers a legacy query `{endpoint_id, in_reply_to, answer}` with `dagent/reply`: `{sent}`.
pub async fn sdk_legacy_reply(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(asker) = endpoint(body.get("endpoint_id")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or_default();
    if text("in_reply_to").is_empty() {
        return validation_error(vec![("in_reply_to".to_string(), "The in_reply_to field is required.".to_string())]);
    }
    let sent = mesh.legacy_reply(&asker, text("in_reply_to"), text("answer")).await;
    if let Err(error) = &sent {
        tracing::debug!(%error, "agent mesh: legacy reply not sent; the asker may be offline");
    }
    json_ok(json!({ "sent": sent.is_ok() }))
}

/// Finishes a call whose handler answered `pending` `{caller: "owner"|endpoint, corr_id, capability, result: {status,
/// result?, reason?}}`: core delivers it once (`agent.action_result` for a peer, `agent-mesh.result` for the owner): `{completed}`.
pub async fn sdk_complete(State(state): State<AppState>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let text = |k: &str| body.get(k).and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_string);
    let (Some(caller), Some(corr_id), Some(capability)) = (text("caller"), text("corr_id"), text("capability")) else {
        let missing = ["caller", "corr_id", "capability"].into_iter().filter(|f| text(f).is_none());
        return validation_error(missing.map(|f| (f.to_string(), format!("The {f} field is required."))).collect());
    };
    let out = &body.get("result").cloned().unwrap_or(Value::Null);
    let result = dlabs_agent_mesh::AgentResult::new(
        out["status"].as_str().unwrap_or("failed"),
        &corr_id,
        out.get("result").and_then(Value::as_object).cloned(),
        out["reason"].as_str().and_then(RefusalReason::from_str_lossy),
    );
    let completed = if caller == "owner" {
        tryr!(mesh.complete_local_call(&corr_id, &capability, &result).await)
    } else if ProjectRef::is_endpoint_id(&caller) {
        tryr!(mesh.complete_action(&caller, &corr_id, &capability, &result).await)
    } else {
        false
    };
    json_ok(json!({ "completed": completed }))
}

/// Checks whether `(sender, corr_id)` is still in an active inbound state (`running`, `running_async`, `completing`): `{live}`.
pub async fn sdk_inbound_live(State(state): State<AppState>, locale: Locale, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let Some(sender) = endpoint(body.get("sender")) else {
        return error(&state, &locale, "agent_mesh.invalid_endpoint", StatusCode::UNPROCESSABLE_ENTITY);
    };
    let corr_id = body.get("corr_id").and_then(Value::as_str).filter(|s| !s.is_empty());
    let Some(corr_id) = corr_id else {
        return validation_error(vec![("corr_id".to_string(), "The corr_id field is required.".to_string())]);
    };
    let live = tryr!(mesh.inbound_is_live(&sender, corr_id).await);
    json_ok(json!({ "live": live }))
}

/// A package reports on a peer task it holds `{local_ref, accept?, status?, progress?, note?}` (`handler` defaults to the
/// calling package): `{state}`, null when no task of that handler has that `local_ref`.
pub async fn sdk_task_report(State(state): State<AppState>, caller: Option<Extension<crate::sdk::PackageCaller>>, body: Bytes) -> Response {
    let mesh = mesh!(state);
    let body = body_object(&body);
    let handler = match &caller {
        Some(Extension(caller)) => caller.slug.clone(),
        None => body.get("handler").and_then(Value::as_str).unwrap_or_default().to_string(),
    };
    let local_ref = body.get("local_ref").map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
    let status = body.get("status").and_then(Value::as_str);
    let progress = body.get("progress").and_then(Value::as_i64);
    let note = body.get("note").and_then(Value::as_str);
    let state_after = tryr!(mesh.task_package_report(&handler, &local_ref, boolean(body.get("accept")), status, progress, note).await);
    json_ok(json!({ "state": state_after }))
}

/// A package links an unlinked inbox task `{local_ref}` it handles after confirming the repo binding.
pub async fn sdk_task_link(
    State(state): State<AppState>,
    caller: Option<Extension<crate::sdk::PackageCaller>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let mesh = mesh!(state);
    let Some(id) = numeric(&id) else { return not_found() };
    let body = body_object(&body);
    let handler = match &caller {
        Some(Extension(caller)) => caller.slug.clone(),
        None => body.get("handler").and_then(Value::as_str).unwrap_or_default().to_string(),
    };
    let local_ref = body.get("local_ref").map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
    match tryr!(mesh.task_package_link(&handler, id, &local_ref).await) {
        Some(task_state) => json_ok(json!({ "id": id, "state": task_state, "local_ref": local_ref })),
        None => (StatusCode::CONFLICT, Json(json!({ "message": "Task cannot be linked." }))).into_response(),
    }
}

async fn loopback_only(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let remote = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    if remote.is_some_and(|addr| !addr.ip().is_loopback()) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Forbidden" }))).into_response();
    }
    next.run(request).await
}

/// Per-call scoped MCP server (`POST /mcp/agent`): loopback peers + live bearer `ScopedCall` token only.
pub async fn agent_mcp_endpoint(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(mesh) = state.agent_mesh.as_ref() else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Unauthorized" }))).into_response();
    };
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
        .unwrap_or_default();
    let scoped = match mesh.scoped_token_resolve(bearer).await {
        Ok(Some(call)) => call,
        Ok(None) => return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Unauthorized" }))).into_response(),
        Err(error) => return failed(&error),
    };

    let raw_value: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(err) => return (StatusCode::OK, Json(JsonRpcResponse::error(None, PARSE_ERROR, format!("Parse error: {err}")))).into_response(),
    };
    let request: JsonRpcRequest = match serde_json::from_value(raw_value) {
        Ok(req) => req,
        Err(err) => return (StatusCode::OK, Json(JsonRpcResponse::error(None, PARSE_ERROR, format!("Invalid JSON-RPC request: {err}")))).into_response(),
    };

    match request.method.as_str() {
        "initialize" => {
            let requested_version = request
                .params
                .as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            let result = InitializeResult {
                protocol_version: requested_version.to_string(),
                capabilities: json!({
                    "tools": { "listChanged": false },
                    "resources": { "listChanged": false },
                    "prompts": { "listChanged": false },
                }),
                server_info: Implementation { name: "DLabsOS agent scope".into(), version: "1.0.0".into() },
                instructions: Some("Read-only tools for one project of the asking peer. They return only data the owner shares with that project.".into()),
            };
            (StatusCode::OK, Json(JsonRpcResponse::success(request.id, serde_json::to_value(result).unwrap_or(Value::Null)))).into_response()
        }
        "notifications/initialized" => StatusCode::ACCEPTED.into_response(),
        "ping" => (StatusCode::OK, Json(JsonRpcResponse::success(request.id, json!({})))).into_response(),
        "tools/list" => {
            let tools = scoped_tools_for(mesh, &scoped);
            let result = ToolsListResult { tools, next_cursor: None };
            (StatusCode::OK, Json(JsonRpcResponse::success(request.id, serde_json::to_value(result).unwrap_or(Value::Null)))).into_response()
        }
        "tools/call" => {
            let Some(params) = request.params.as_ref() else {
                return (StatusCode::OK, Json(JsonRpcResponse::error(request.id, INVALID_PARAMS, "Missing [name] parameter."))).into_response();
            };
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return (StatusCode::OK, Json(JsonRpcResponse::error(request.id, INVALID_PARAMS, "Missing [name] parameter."))).into_response();
            };
            let empty = json!({});
            let arguments = params.get("arguments").unwrap_or(&empty);
            let res = invoke_scoped_tool(mesh, &scoped, name, arguments).await;
            (StatusCode::OK, Json(JsonRpcResponse::success(request.id, serde_json::to_value(res).unwrap_or(Value::Null)))).into_response()
        }
        _ => (StatusCode::OK, Json(JsonRpcResponse::error(request.id, dlabs_mcp::METHOD_NOT_FOUND, format!("Unknown method: {}", request.method)))).into_response(),
    }
}

fn scoped_tools_for(mesh: &AgentMesh, call: &ScopedCall) -> Vec<ToolDefinition> {
    let Some(cap) = mesh.registry.capability(&call.capability).filter(|c| !c.owner_only) else {
        return Vec::new();
    };
    cap.scoped_tools
        .into_iter()
        .map(|tool| ToolDefinition {
            name: tool.name,
            description: tool.description,
            input_schema: tool.input_schema,
        })
        .collect()
}

async fn invoke_scoped_tool(mesh: &AgentMesh, scoped: &ScopedCall, tool_name: &str, arguments: &Value) -> ToolCallResult {
    let Some(cap) = mesh.registry.capability(&scoped.capability).filter(|c| !c.owner_only) else {
        return ToolCallResult::error("This capability is not available to peers.");
    };
    if !cap.scoped_tools.iter().any(|t| t.name == tool_name) {
        return ToolCallResult::error(format!("Unknown scoped tool: {tool_name}"));
    }

    let mut args = arguments.as_object().cloned().unwrap_or_default();
    args.insert("project_ref".into(), scoped.project.to_value());

    args.remove("_repo_path");

    if mesh.gates.is_repo_scoped(&scoped.capability) {
        let bound = match mesh.repo_bound(&scoped.project).await {
            Ok(Some(path)) => path,
            _ => return ToolCallResult::error("This project's repo is not available here."),
        };
        if scoped.repo_path.as_deref() != Some(bound.as_str()) {
            return ToolCallResult::error("This project's repo is not available here.");
        }
        args.insert("_repo_path".into(), json!(bound));
    } else if let Some(path) = &scoped.repo_path {
        args.insert("_repo_path".into(), json!(path));
    }

    match tool_name {
        "repo_activity" => {
            if let Err(msg) = validate_date_range(&args, 7, dlabs_agent_mesh::limits::ACTIVITY_RANGE_MAX_DAYS) {
                return ToolCallResult::error(msg);
            }
        }
        "member_activity" => {
            if args.get("person").and_then(Value::as_str).map(str::trim).unwrap_or_default().is_empty() {
                return ToolCallResult::error("person is required.");
            }
            if let Err(msg) = validate_date_range(&args, 6, dlabs_agent_mesh::limits::READ_RANGE_MAX_DAYS) {
                return ToolCallResult::error(msg);
            }
        }
        _ => {}
    }

    let corr_id = format!("scoped-{}", uuid::Uuid::new_v4().simple());
    let call = AgentCall { capability: scoped.capability.clone(), args, caller: Caller::owner(), corr_id, question: None };
    let out = match (cap.handler)(call).await {
        Ok(out) => out,
        Err(HandlerError::AnswererUnavailable) => return ToolCallResult::error("Answerer is unavailable."),
        Err(HandlerError::AnswerFailed { .. }) => return ToolCallResult::error("The scoped tool could not complete."),
        Err(HandlerError::Failed(err)) => return ToolCallResult::error(err),
    };

    let payload = match out {
        HandlerOutput::Result(res) => {
            if res.status != "answered" && res.status != "done" {
                let msg = res.result.as_ref().and_then(|r| r.get("summary")).and_then(Value::as_str).unwrap_or("This request could not be completed.");
                return ToolCallResult::error(msg);
            }
            res.result.map(|r| r.get("data").cloned().unwrap_or(Value::Object(r))).unwrap_or(Value::Null)
        }
        HandlerOutput::Fields(mut fields) => fields.remove("data").unwrap_or(Value::Object(fields)),
        HandlerOutput::Text(text) => return ToolCallResult::text(text),
    };

    let sanitized = sanitize_scoped_output(tool_name, payload);
    ToolCallResult::text(serde_json::to_string(&sanitized).unwrap_or_default())
}

fn sanitize_line_field(obj: &mut Map<String, Value>, key: &str, max: usize) {
    if let Some(val) = obj.get(key).and_then(Value::as_str) {
        obj.insert(key.into(), json!(untrusted_line(val, max)));
    }
}

fn sanitize_scoped_output(tool_name: &str, mut value: Value) -> Value {
    match tool_name {
        "repo_activity" => {
            if let Some(tasks) = value.get_mut("tasks").and_then(Value::as_array_mut) {
                for task in tasks.iter_mut().filter_map(Value::as_object_mut) {
                    sanitize_line_field(task, "title", 200);
                }
            }
            if let Some(commits) = value.get_mut("commits").and_then(Value::as_array_mut) {
                for commit in commits.iter_mut().filter_map(Value::as_object_mut) {
                    sanitize_line_field(commit, "subject", 200);
                    sanitize_line_field(commit, "refs", 200);
                }
            }
        }
        "member_activity" => {
            if let Some(obj) = value.as_object_mut() {
                sanitize_line_field(obj, "person", 120);
                if let Some(tasks) = obj.get_mut("tasks").and_then(Value::as_array_mut) {
                    for task in tasks.iter_mut().filter_map(Value::as_object_mut) {
                        sanitize_line_field(task, "title", 200);
                        sanitize_line_field(task, "module", 120);
                    }
                }
                if let Some(changes) = obj.get_mut("status_changes").and_then(Value::as_array_mut) {
                    for change in changes.iter_mut().filter_map(Value::as_object_mut) {
                        sanitize_line_field(change, "task", 200);
                    }
                }
            }
        }
        _ => {}
    }
    value
}
