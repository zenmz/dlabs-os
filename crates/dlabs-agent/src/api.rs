//! HTTP and Server-Sent Events API compatible with aichatd specification.

use crate::error::AgentError;
use crate::manager::AgentManager;
use crate::provider::{self, McpHttp, ProviderTurn, SessionSpec, TurnError, cap_names, peer_guard};
use crate::turns::{self, TurnRegistry};
use crate::types::{McpServerConfig, SessionConfig, TurnResult};
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::oneshot;
use tokio_stream::wrappers::ReceiverStream;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio_stream::{Stream, StreamExt};
use tokio_util::sync::CancellationToken;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

/// Configuration for the Agent HTTP and SSE server.
#[derive(Debug, Clone)]
pub struct AgentServerConfig {
    pub addr: SocketAddr,
    pub allow_origin: String,
}

impl Default for AgentServerConfig {
    fn default() -> Self {
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], 3037)),
            allow_origin: "*".to_string(),
        }
    }
}

/// Handle to a running Agent HTTP server.
#[derive(Debug)]
pub struct AgentHandle {
    pub addr: SocketAddr,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl AgentHandle {
    pub fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

#[derive(Clone)]
struct AppState {
    manager: Arc<AgentManager>,
    turns: Arc<TurnRegistry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageRequest {
    pub text: String,
    #[serde(default)]
    pub started: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub append_prompt: Option<String>,
    pub mcp_servers: Option<HashMap<String, McpServerConfig>>,
    pub cwd: Option<PathBuf>,
    pub tools: Option<Vec<String>>,
    /// Owner sessions: the core's state endpoint, asked by the write guard before every file write.
    pub peer_state_url: Option<String>,
    /// `claude` (default), `agy` or `codex`.
    pub provider: Option<String>,
    /// The provider's own session id from the previous turn (agy, Codex); Claude resumes by the URL id.
    pub resume_handle: Option<String>,
    /// One-shot prompts: a non-Claude session is closed after the turn instead of idling in the pool.
    #[serde(default)]
    pub ephemeral: bool,
}

/// `MessageRequest` plus the turn id and callback; a separate struct because `MessageRequest` denies unknown fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnRequest {
    pub text: String,
    #[serde(default)]
    pub started: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub append_prompt: Option<String>,
    pub mcp_servers: Option<HashMap<String, McpServerConfig>>,
    pub cwd: Option<PathBuf>,
    pub tools: Option<Vec<String>>,
    pub peer_state_url: Option<String>,
    pub provider: Option<String>,
    pub resume_handle: Option<String>,
    #[serde(default)]
    pub ephemeral: bool,
    pub turn_id: String,
    pub callback_url: Option<String>,
}

impl TurnRequest {
    fn into_message(self) -> MessageRequest {
        MessageRequest {
            text: self.text,
            started: self.started,
            model: self.model,
            effort: self.effort,
            append_prompt: self.append_prompt,
            mcp_servers: self.mcp_servers,
            cwd: self.cwd,
            tools: self.tools,
            peer_state_url: self.peer_state_url,
            provider: self.provider,
            resume_handle: self.resume_handle,
            ephemeral: self.ephemeral,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedMcp {
    pub url: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IsolatedMessageRequest {
    pub text: String,
    #[serde(default)]
    pub started: bool,
    pub append_prompt: Option<String>,
    pub scoped_mcp: Option<ScopedMcp>,
    /// Limited to the closed `ISOLATED_MODELS` list, so a caller can never raise the cost.
    pub model: Option<String>,
    pub provider: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageResponse {
    pub reply: String,
    pub cost_usd: f64,
    pub cost_known: bool,
    pub provider: String,
    pub resume_handle: Option<String>,
    pub usage: MessageUsage,
}

#[derive(Debug, Serialize)]
pub struct MessageUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Deserialize)]
struct ModelsQuery {
    provider: Option<String>,
}

/// Starts the agent server listening on the configured socket address.
pub async fn start_agent_server(
    server_config: AgentServerConfig,
    manager: Arc<AgentManager>,
) -> Result<AgentHandle, crate::error::AgentError> {
    manager.start_eviction_loop();
    manager.providers().start_sweeper();
    let state = AppState { manager, turns: Arc::new(TurnRegistry::with_http_notify()) };
    {
        // Finished turns are kept for an hour so a late poll still finds the reply.
        let turns = Arc::clone(&state.turns);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                tick.tick().await;
                turns.prune();
            }
        });
    }

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/models", get(models))
        .route("/v1/invalidate", post(invalidate))
        .route("/v1/sessions/{id}/messages", post(send_message))
        .route("/v1/sessions/{id}/turns", post(start_turn))
        .route("/v1/turns/{turn_id}", get(turn_status))
        .route("/v1/sessions/{id}/isolated-messages", post(send_isolated_message))
        .route("/v1/sessions/{id}/stream", post(stream_message))
        .route("/v1/orchestrate", post(orchestrate))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&server_config.addr).await?;
    let bound_addr = listener.local_addr()?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel();

    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    Ok(AgentHandle {
        addr: bound_addr,
        shutdown_tx: Some(shutdown_tx),
    })
}

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

/// An error with a machine-readable `code` (provider_unavailable, capability_missing, isolation_unsupported, provider_conflict, auth, timeout, cancelled, cli).
fn provider_error(e: &TurnError) -> Response {
    let status = StatusCode::from_u16(e.code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(json!({ "error": e.message, "code": e.code.as_str() }))).into_response()
}

fn fail(status: StatusCode, message: impl Into<String>) -> (StatusCode, Value) {
    (status, json!({ "error": message.into() }))
}

fn provider_fail(e: &TurnError) -> (StatusCode, Value) {
    let status = StatusCode::from_u16(e.code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, json!({ "error": e.message, "code": e.code.as_str() }))
}

/// `claude` when absent; anything outside the known list is a 422 like any invalid body.
fn provider_of(requested: Option<&str>) -> Result<&'static str, (StatusCode, Value)> {
    let name = requested.unwrap_or("claude");
    provider::PROVIDERS.iter().copied().find(|p| *p == name).ok_or_else(|| {
        fail(StatusCode::UNPROCESSABLE_ENTITY, format!("provider must be one of: {}.", provider::PROVIDERS.join(", ")))
    })
}

fn loopback_http(url: &str) -> Option<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host_ok = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]" | "::1"));
    (parsed.scheme() == "http" && host_ok).then_some(parsed)
}

/// The core's per-session state endpoint, loopback only.
pub fn peer_state_url(url: &str) -> Result<String, String> {
    let ok = loopback_http(url).is_some_and(|u| {
        let segments: Vec<&str> = u.path().trim_start_matches('/').split('/').collect();
        matches!(segments.as_slice(), ["api", "ai-chat", session, "state"] if !session.is_empty())
    });
    if ok { Ok(url.to_string()) } else { Err("peer_state_url must be the loopback /api/ai-chat/{session}/state endpoint.".into()) }
}

/// The only MCP server an isolated session may get: the core's per-call agent scope server, on loopback only.
pub fn scoped_mcp_server(scoped: &ScopedMcp) -> Result<HashMap<String, McpServerConfig>, String> {
    if !loopback_http(&scoped.url).is_some_and(|u| u.path().ends_with("/mcp/agent")) {
        return Err("scoped_mcp.url must be the loopback /mcp/agent endpoint.".into());
    }
    if scoped.token.is_empty() {
        return Err("scoped_mcp.token is required.".into());
    }
    let headers = HashMap::from([("Authorization".to_string(), format!("Bearer {}", scoped.token))]);
    Ok(HashMap::from([(
        crate::driver::claude_cli::SCOPED_SERVER.to_string(),
        McpServerConfig { server_type: "http".into(), url: Some(scoped.url.clone()), headers: Some(headers), command: None, args: None },
    )]))
}

fn workspace_dir(manager: &AgentManager) -> PathBuf {
    manager.cli().map(|c| c.workspace_dir.clone()).unwrap_or_else(|| crate::driver::claude_cli::ClaudeCliDriver::new().workspace_dir)
}

async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    let active = state.manager.active_count().await + state.manager.providers().pool.active_count().await;
    let cli = state.manager.cli();
    let binary = cli.and_then(|c| c.cli_path.as_ref()).map(|p| p.to_string_lossy().into_owned());
    let auth = cli.map(|c| c.auth_mode()).unwrap_or("");
    let all_caps: std::collections::BTreeSet<provider::Cap> = provider::Cap::ALL.into_iter().collect();
    let mut providers = serde_json::Map::new();
    providers.insert(
        "claude".into(),
        json!({
            "binary": binary,
            "available": binary.is_some(),
            "auth": auth,
            "capabilities": cap_names(&all_caps),
            "isolated_ok": true,
            "experimental": false,
        }),
    );
    providers.extend(state.manager.providers().health());
    Json(json!({
        "status": "ok",
        "claude_cli": binary,
        "active_sessions": active,
        "auth": auth,
        "fallback_token_configured": cli.is_some_and(|c| c.fallback_token_configured()),
        "features": ["isolated", "isolated_model", "models", "providers", "stream", "turns"],
        "providers": providers,
    }))
}

async fn models(State(state): State<AppState>, Query(query): Query<ModelsQuery>) -> Response {
    let provider = match provider_of(query.provider.as_deref()) {
        Ok(p) => p,
        Err((status, body)) => return (status, Json(body)).into_response(),
    };
    if provider != "claude" {
        return match state.manager.providers().models(provider).await {
            Ok(models) => Json(json!({ "models": models })).into_response(),
            Err(e) => provider_error(&e),
        };
    }
    match state.manager.probe_models().await {
        Ok(models) => (StatusCode::OK, Json(json!({ "models": models }))).into_response(),
        Err(e) => error(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

async fn invalidate(State(state): State<AppState>) -> impl IntoResponse {
    let count = state.manager.invalidate_all().await + state.manager.providers().invalidate().await;
    Json(json!({ "invalidated": count }))
}

fn claude_body(res: TurnResult, session_id: &str) -> Value {
    serde_json::to_value(MessageResponse {
        reply: res.reply,
        cost_usd: res.cost_usd,
        cost_known: true,
        provider: "claude".into(),
        resume_handle: Some(session_id.to_string()),
        usage: MessageUsage { input_tokens: res.usage.input_tokens, output_tokens: res.usage.output_tokens },
    })
    .unwrap_or(Value::Null)
}

fn provider_body(res: ProviderTurn, provider: &str) -> Value {
    serde_json::to_value(MessageResponse {
        reply: res.reply,
        cost_usd: res.cost_usd,
        cost_known: res.cost_known,
        provider: provider.into(),
        resume_handle: res.resume_handle,
        usage: MessageUsage { input_tokens: res.usage.input_tokens, output_tokens: res.usage.output_tokens },
    })
    .unwrap_or(Value::Null)
}

async fn run_claude(state: &AppState, config: SessionConfig, text: &str) -> (StatusCode, Value) {
    let session_id = config.session_id.clone();
    let session_arc = match state.manager.get_or_create(config).await {
        Ok(s) => s,
        Err(AgentError::SessionModeConflict(_)) => {
            return fail(StatusCode::CONFLICT, "The session is live in the other mode (isolated vs regular).");
        }
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let mut session = session_arc.lock().await;
    match session.run_turn_sync(text).await {
        Ok(res) => (StatusCode::OK, claude_body(res, &session_id)),
        Err(AgentError::PermissionDenied(reason)) => {
            (StatusCode::UNPROCESSABLE_ENTITY, json!({ "error": reason, "cost_usd": 0.0 }))
        }
        Err(AgentError::Turn { message, cost_usd, budget_exceeded }) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": message, "cost_usd": cost_usd, "budget_exceeded": budget_exceeded }),
        ),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn send_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<MessageRequest>,
) -> Response {
    let (status, body) = run_message(state, session_id, body).await;
    (status, Json(body)).into_response()
}

/// The whole owner turn, shared by `/messages` (blocking) and `/turns` (background).
async fn run_message(state: AppState, session_id: String, mut body: MessageRequest) -> (StatusCode, Value) {
    let provider = match provider_of(body.provider.as_deref()) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let peer_state = match body.peer_state_url.as_deref().map(peer_state_url).transpose() {
        Ok(url) => url,
        Err(e) => return fail(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    if let Some(servers) = body.mcp_servers.as_mut() {
        state.manager.authorize_mcp(servers);
    }
    if provider != "claude" {
        let cwd = body.cwd.clone().unwrap_or_else(|| workspace_dir(&state.manager));
        let _ = std::fs::create_dir_all(&cwd);
        let mcp_servers = body
            .mcp_servers
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(name, s)| {
                let url = s.url.filter(|u| !u.is_empty())?;
                Some((name, McpHttp { url, headers: s.headers.unwrap_or_default().into_iter().collect() }))
            })
            .collect();
        let spec = SessionSpec {
            session_key: session_id.clone(),
            cwd,
            resume_handle: body.resume_handle,
            model: body.model,
            effort: body.effort,
            system_prompt: body.append_prompt,
            tools: body.tools,
            mcp_servers,
            isolated: false,
            write_guard: peer_state.map(peer_guard),
            env: Default::default(),
        };
        let req = provider::TurnRequest { key: session_id, text: body.text, started: body.started, ephemeral: body.ephemeral, spec };
        return match state.manager.providers().run(provider, req).await {
            Ok(res) => (StatusCode::OK, provider_body(res, provider)),
            Err(e) => provider_fail(&e),
        };
    }
    let config = SessionConfig {
        session_id,
        started: body.started,
        model: body.model,
        effort: body.effort,
        system_prompt: body.append_prompt,
        cwd: body.cwd,
        mcp_servers: body.mcp_servers,
        tools: body.tools,
        max_budget_usd: None,
        isolated: false,
        peer_state_url: peer_state,
        api_key: None,
    };
    run_claude(&state, config, &body.text).await
}

/// Starts an owner turn in the background: 202 now, result through `GET /v1/turns/{id}` and the callback.
async fn start_turn(State(state): State<AppState>, Path(session_id): Path<String>, Json(body): Json<TurnRequest>) -> Response {
    if !turns::valid_turn_id(&body.turn_id) {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "turn_id must be 8-64 letters, digits or dashes.");
    }
    let callback = match body.callback_url.as_deref().map(|url| turns::callback_url(url, &body.turn_id)).transpose() {
        Ok(url) => url,
        Err(e) => return error(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    if let Some(url) = body.peer_state_url.as_deref()
        && let Err(e) = peer_state_url(url)
    {
        return error(StatusCode::UNPROCESSABLE_ENTITY, e);
    }

    let turn_id = body.turn_id.clone();
    let message = body.into_message();
    let run_state = state.clone();
    let work = Box::pin(async move {
        let (status, body) = run_message(run_state, session_id, message).await;
        (status.as_u16(), body)
    });
    match state.turns.start(&turn_id, work, callback) {
        Ok(()) => (StatusCode::ACCEPTED, Json(json!({ "turn_id": turn_id, "status": "running" }))).into_response(),
        Err(e) => error(StatusCode::CONFLICT, e),
    }
}

async fn turn_status(State(state): State<AppState>, Path(turn_id): Path<String>) -> Response {
    let Some(turn) = state.turns.get(&turn_id) else {
        return error(StatusCode::NOT_FOUND, turns::UNKNOWN);
    };
    if turn.running {
        return Json(json!({ "turn_id": turn_id, "status": "running" })).into_response();
    }
    Json(json!({ "turn_id": turn_id, "status": "done", "http_status": turn.http_status, "body": turn.body })).into_response()
}

async fn send_isolated_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<IsolatedMessageRequest>,
) -> Response {
    let provider = match provider_of(body.provider.as_deref()) {
        Ok(p) => p,
        Err((status, body)) => return (status, Json(body)).into_response(),
    };
    if provider != "claude" {
        let e = state.manager.providers().refuse_isolated(provider, &session_id, &workspace_dir(&state.manager));
        return provider_error(&e);
    }
    if let Some(model) = body.model.as_deref()
        && !crate::driver::claude_cli::ISOLATED_MODELS.contains(&model)
    {
        return error(StatusCode::UNPROCESSABLE_ENTITY, "model must be haiku or sonnet.");
    }
    let mcp_servers = match body.scoped_mcp.as_ref().map(scoped_mcp_server).transpose() {
        Ok(m) => m,
        Err(e) => return error(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let config = SessionConfig {
        session_id,
        started: body.started,
        model: body.model,
        effort: None,
        system_prompt: body.append_prompt,
        cwd: None,
        mcp_servers,
        tools: Some(vec![]),
        max_budget_usd: Some(0.10),
        isolated: true,
        peer_state_url: None,
        api_key: None,
    };
    let (status, body) = run_claude(&state, config, &body.text).await;
    (status, Json(body)).into_response()
}

/// `POST /v1/orchestrate` — one request for the whole orchestration: lead, workers, prompt.
#[derive(Debug, Deserialize)]
struct OrchestrateRequest {
    cwd: Option<String>,
    prompt: String,
    #[serde(default)]
    preamble: String,
    #[serde(default)]
    worker_preamble: String,
    lead: OrchestrateMember,
    workers: Vec<OrchestrateMember>,
    #[serde(default)]
    session: String,
}

#[derive(Debug, Deserialize)]
struct OrchestrateMember {
    id: String,
    #[serde(default)]
    label: String,
    provider: String,
    #[serde(default)]
    model: String,
}

impl OrchestrateMember {
    fn into_member(self) -> crate::orchestrator::Member {
        crate::orchestrator::Member { id: self.id, label: self.label, provider: self.provider, model: self.model }
    }
}

/// Owns the orchestration's cancellation token: dropping the SSE stream (the client left) stops every turn.
struct CancelOnDrop<S> {
    inner: S,
    cancel: CancellationToken,
}

impl<S: Stream + Unpin> Stream for CancelOnDrop<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.inner).poll_next(cx)
    }
}

impl<S> Drop for CancelOnDrop<S> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

async fn orchestrate(
    State(state): State<AppState>,
    Json(body): Json<OrchestrateRequest>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, (StatusCode, Json<Value>)> {
    if body.workers.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error": "the orchestrator needs at least one worker"})),
        ));
    }
    let runner = std::sync::Arc::new(crate::orchestrator::ProviderRunner {
        providers: state.manager.providers(),
        manager: state.manager.clone(),
        cwd: body.cwd.unwrap_or_default(),
    });
    let request = crate::orchestrator::Orchestration {
        cwd: String::new(),
        prompt: body.prompt,
        preamble: body.preamble,
        worker_preamble: body.worker_preamble,
        lead: body.lead.into_member(),
        workers: body.workers.into_iter().map(OrchestrateMember::into_member).collect(),
        session: body.session,
        cancel: CancellationToken::new(),
    };

    let cancel = request.cancel.clone();
    let (tx, rx) = tokio::sync::mpsc::channel::<crate::types::AgentEvent>(64);
    tokio::spawn(async move {
        let sink = tx.clone();
        let outcome = crate::orchestrator::run(runner, request, move |event| {
            let _ = sink.try_send(event);
        })
        .await;
        match outcome {
            Ok(_) => {}
            Err(error) => {
                let _ = tx.send(crate::types::AgentEvent::Error { message: error.to_string() }).await;
            }
        }
        let _ = tx.send(crate::types::AgentEvent::Done { stop_reason: None, cancelled: false }).await;
    });

    let stream = CancelOnDrop { inner: ReceiverStream::new(rx), cancel }.map(|event| {
        let json_str = serde_json::to_string(&event).unwrap_or_default();
        let event_name = match &event {
            crate::types::AgentEvent::TextDelta { .. } => "text_delta",
            crate::types::AgentEvent::ToolUse { .. } => "tool_use",
            crate::types::AgentEvent::ToolResult { .. } => "tool_result",
            crate::types::AgentEvent::Usage { .. } => "usage",
            crate::types::AgentEvent::Cost { .. } => "cost",
            crate::types::AgentEvent::Error { .. } => "error",
            crate::types::AgentEvent::Done { .. } => "done",
            crate::types::AgentEvent::Delegate { .. } => "delegate",
            crate::types::AgentEvent::TaskText { .. } => "task_text",
            crate::types::AgentEvent::TaskDone { .. } => "task_done",
        };
        Ok(Event::default().event(event_name).data(json_str))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn stream_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(mut body): Json<MessageRequest>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, (StatusCode, Json<Value>)> {
    if let Some(servers) = body.mcp_servers.as_mut() {
        state.manager.authorize_mcp(servers);
    }
    let config = SessionConfig {
        session_id: session_id.clone(),
        started: body.started,
        model: body.model,
        effort: body.effort,
        system_prompt: body.append_prompt,
        cwd: body.cwd,
        mcp_servers: body.mcp_servers,
        tools: body.tools,
        max_budget_usd: None,
        isolated: false,
        peer_state_url: body.peer_state_url,
        api_key: None,
    };

    let session_arc = state
        .manager
        .get_or_create(config)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let mut session = session_arc.lock().await;
    let (rx, _cancel) = session
        .send_message(&body.text)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?;

    let stream = ReceiverStream::new(rx).map(|event| {
        let json_str = serde_json::to_string(&event).unwrap_or_default();
        let event_name = match &event {
            crate::types::AgentEvent::TextDelta { .. } => "text_delta",
            crate::types::AgentEvent::ToolUse { .. } => "tool_use",
            crate::types::AgentEvent::ToolResult { .. } => "tool_result",
            crate::types::AgentEvent::Usage { .. } => "usage",
            crate::types::AgentEvent::Cost { .. } => "cost",
            crate::types::AgentEvent::Error { .. } => "error",
            crate::types::AgentEvent::Done { .. } => "done",
            crate::types::AgentEvent::Delegate { .. } => "delegate",
            crate::types::AgentEvent::TaskText { .. } => "task_text",
            crate::types::AgentEvent::TaskDone { .. } => "task_done",
        };
        Ok(Event::default().event(event_name).data(json_str))
    });

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
