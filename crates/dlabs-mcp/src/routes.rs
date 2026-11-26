use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::auth::{AuthConfig, verify_mcp_token_middleware};
use crate::protocol::{JsonRpcRequest, JsonRpcResponse, PARSE_ERROR};
use crate::server::McpServer;
use crate::tool::SESSION_HEADER;

#[derive(Clone)]
pub struct AppState {
    pub server: Arc<McpServer>,
    pub auth_config: AuthConfig,
}

/// `POST /mcp/dlabs`: loopback peers only, bearer token when one is configured.
pub fn router(server: Arc<McpServer>, auth_config: AuthConfig) -> Router {
    let state = AppState {
        server,
        auth_config: auth_config.clone(),
    };

    Router::new()
        .route("/mcp/dlabs", post(handle_mcp_endpoint))
        .layer(middleware::from_fn(move |req, next| {
            verify_mcp_token_middleware(auth_config.clone(), req, next)
        }))
        .layer(middleware::from_fn(loopback_only))
        .with_state(state)
}

/// Requests without a socket peer (in-process callers) pass; a TCP peer must be loopback.
async fn loopback_only(request: Request, next: Next) -> Response {
    let remote = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    if remote.is_some_and(|addr| !addr.ip().is_loopback()) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Forbidden" }))).into_response();
    }
    next.run(request).await
}

pub async fn handle_mcp_endpoint(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let raw_value = match body {
        Ok(Json(v)) => v,
        Err(err) => {
            let error_resp = JsonRpcResponse::error(
                None,
                PARSE_ERROR,
                format!("Parse error: {err}"),
            );
            return (StatusCode::OK, Json(error_resp)).into_response();
        }
    };

    let request: JsonRpcRequest = match serde_json::from_value(raw_value) {
        Ok(req) => req,
        Err(err) => {
            let error_resp = JsonRpcResponse::error(
                None,
                PARSE_ERROR,
                format!("Invalid JSON-RPC request: {err}"),
            );
            return (StatusCode::OK, Json(error_resp)).into_response();
        }
    };

    let session = headers.get(SESSION_HEADER).and_then(|v| v.to_str().ok());
    match state.server.handle_request(request, session).await {
        Some(resp) => (StatusCode::OK, Json(resp)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
