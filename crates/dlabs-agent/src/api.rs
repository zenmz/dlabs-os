//! HTTP and Server-Sent Events API compatible with aichatd specification.

use crate::manager::AgentManager;
use crate::types::{McpServerConfig, SessionConfig};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use axum::Router;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::oneshot;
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
    pub peer_state_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScopedMcp {
    pub url: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
pub struct IsolatedMessageRequest {
    pub text: String,
    #[serde(default)]
    pub started: bool,
    pub append_prompt: Option<String>,
    pub scoped_mcp: Option<ScopedMcp>,
}

#[derive(Debug, Serialize)]
pub struct MessageResponse {
    pub reply: String,
    pub cost_usd: f64,
    pub usage: MessageUsage,
}

#[derive(Debug, Serialize)]
pub struct MessageUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Starts the agent server listening on the configured socket address.
pub async fn start_agent_server(
    server_config: AgentServerConfig,
    manager: Arc<AgentManager>,
) -> Result<AgentHandle, crate::error::AgentError> {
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

async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    let active = state.manager.active_count().await;
    Json(serde_json::json!({
        "status": "ok",
        "active_sessions": active,
        "features": ["isolated", "models", "stream"],
    }))
}

async fn models(State(state): State<AppState>) -> impl IntoResponse {
    match state.manager.probe_models().await {
        Ok(models) => (StatusCode::OK, Json(serde_json::json!({ "models": models }))).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn invalidate(State(state): State<AppState>) -> impl IntoResponse {
    let count = state.manager.invalidate_all().await;
    Json(serde_json::json!({ "invalidated": count }))
}

async fn send_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<MessageRequest>,
) -> impl IntoResponse {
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

    let session_res = state.manager.get_or_create(config).await;
    let session_arc = match session_res {
        Ok(s) => s,
        Err(crate::error::AgentError::SessionModeConflict(_)) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "The session is live in the other mode (isolated vs regular)."
                })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let mut session = session_arc.lock().await;
    match session.run_turn_sync(&body.text).await {
        Ok(res) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "reply": res.reply,
                "cost_usd": res.cost_usd,
                "usage": {
                    "input_tokens": res.usage.input_tokens,
                    "output_tokens": res.usage.output_tokens,
                }
            })),
        )
            .into_response(),
        Err(crate::error::AgentError::PermissionDenied(reason)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": reason,
                "cost_usd": 0.0,
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn send_isolated_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<IsolatedMessageRequest>,
) -> impl IntoResponse {
    let mut mcp_servers = None;
    if let Some(ref scoped) = body.scoped_mcp {
        let mut map = HashMap::new();
        let mut headers = HashMap::new();
        headers.insert("Authorization".to_string(), format!("Bearer {}", scoped.token));
        map.insert(
            "scope".to_string(),
            McpServerConfig {
                server_type: "http".to_string(),
                url: Some(scoped.url.clone()),
                headers: Some(headers),
                command: None,
                args: None,
            },
        );
        mcp_servers = Some(map);
    }

    let config = SessionConfig {
        session_id: session_id.clone(),
        started: body.started,
        model: None,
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

    let session_res = state.manager.get_or_create(config).await;
    let session_arc = match session_res {
        Ok(s) => s,
        Err(crate::error::AgentError::SessionModeConflict(_)) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "The session is live in the other mode (isolated vs regular)."
                })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let mut session = session_arc.lock().await;
    match session.run_turn_sync(&body.text).await {
        Ok(res) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "reply": res.reply,
                "cost_usd": res.cost_usd,
                "usage": {
                    "input_tokens": res.usage.input_tokens,
                    "output_tokens": res.usage.output_tokens,
                }
            })),
        )
            .into_response(),
        Err(crate::error::AgentError::PermissionDenied(reason)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": reason,
                "cost_usd": 0.0,
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn stream_message(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<MessageRequest>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, (StatusCode, Json<serde_json::Value>)> {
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

    let session_arc = state.manager.get_or_create(config).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
    })?;

    let mut session = session_arc.lock().await;
    let (rx, _cancel) = session.send_message(&body.text).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
    })?;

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
