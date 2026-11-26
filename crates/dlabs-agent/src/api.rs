//! HTTP and Server-Sent Events API compatible with aichatd specification.

use crate::error::AgentError;
use crate::manager::AgentManager;
use crate::provider::{self, McpHttp, ProviderTurn, SessionSpec, TurnError, TurnRequest, cap_names, peer_guard};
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
use tokio_stream::{Stream, StreamExt};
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
    let state = AppState { manager };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/models", get(models))
        .route("/v1/invalidate", post(invalidate))
        .route("/v1/sessions/{id}/messages", post(send_message))
        .route("/v1/sessions/{id}/isolated-messages", post(send_isolated_message))
        .route("/v1/sessions/{id}/stream", post(stream_message))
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

/// `claude` when absent; anything outside the known list is a 422 like any invalid body.
fn provider_of(requested: Option<&str>) -> Result<&'static str, Box<Response>> {
    let name = requested.unwrap_or("claude");
    provider::PROVIDERS.iter().copied().find(|p| *p == name).ok_or_else(|| {
        Box::new(error(StatusCode::UNPROCESSABLE_ENTITY, format!("provider must be one of: {}.", provider::PROVIDERS.join(", "))))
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
        "features": ["isolated", "isolated_model", "models", "providers", "stream"],
        "providers": providers,
    }))
}

async fn models(State(state): State<AppState>, Query(query): Query<ModelsQuery>) -> Response {
    let provider = match provider_of(query.provider.as_deref()) {
        Ok(p) => p,
        Err(r) => return *r,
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

fn claude_reply(res: TurnResult, session_id: &str) -> Response {
    Json(MessageResponse {
        reply: res.reply,
        cost_usd: res.cost_usd,
        cost_known: true,
        provider: "claude".into(),
        resume_handle: Some(session_id.to_string()),
        usage: MessageUsage { input_tokens: res.usage.input_tokens, output_tokens: res.usage.output_tokens },
    })
    .into_response()
}

fn provider_reply(res: ProviderTurn, provider: &str) -> Response {
    Json(MessageResponse {
        reply: res.reply,
        cost_usd: res.cost_usd,
        cost_known: res.cost_known,
        provider: provider.into(),
        resume_handle: res.resume_handle,
        usage: MessageUsage { input_tokens: res.usage.input_tokens, output_tokens: res.usage.output_tokens },
    })
    .into_response()
}

async fn run_claude(state: &AppState, config: SessionConfig, text: &str) -> Response {
    let session_id = config.session_id.clone();
    let session_arc = match state.manager.get_or_create(config).await {
        Ok(s) => s,
        Err(AgentError::SessionModeConflict(_)) => {
            return error(StatusCode::CONFLICT, "The session is live in the other mode (isolated vs regular).");
        }
        Err(e) => return error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let mut session = session_arc.lock().await;
    match session.run_turn_sync(text).await {
        Ok(res) => claude_reply(res, &session_id),
        Err(AgentError::PermissionDenied(reason)) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": reason, "cost_usd": 0.0 }))).into_response()
        }
        Err(AgentError::Turn { message, cost_usd, budget_exceeded }) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": message, "cost_usd": cost_usd, "budget_exceeded": budget_exceeded })),
        )
            .into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn send_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(mut body): Json<MessageRequest>,
) -> Response {
    let provider = match provider_of(body.provider.as_deref()) {
        Ok(p) => p,
        Err(r) => return *r,
    };
    let peer_state = match body.peer_state_url.as_deref().map(peer_state_url).transpose() {
        Ok(url) => url,
        Err(e) => return error(StatusCode::UNPROCESSABLE_ENTITY, e),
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
        let req = TurnRequest { key: session_id, text: body.text, started: body.started, ephemeral: body.ephemeral, spec };
        return match state.manager.providers().run(provider, req).await {
            Ok(res) => provider_reply(res, provider),
            Err(e) => provider_error(&e),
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

async fn send_isolated_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<IsolatedMessageRequest>,
) -> Response {
    let provider = match provider_of(body.provider.as_deref()) {
        Ok(p) => p,
        Err(r) => return *r,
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
    run_claude(&state, config, &body.text).await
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
        };
        Ok(Event::default().event(event_name).data(json_str))
    });

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
