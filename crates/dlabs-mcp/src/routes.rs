use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;

use crate::auth::{verify_mcp_token_middleware, AuthConfig};
use crate::protocol::{JsonRpcRequest, JsonRpcResponse, PARSE_ERROR};
use crate::server::McpServer;

#[derive(Clone)]
pub struct AppState {
    pub server: Arc<McpServer>,
    pub auth_config: AuthConfig,
}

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
        .with_state(state)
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

    if let Some(taint_hdr) = headers.get("x-peer-data-tainted").and_then(|v| v.to_str().ok()) {
        if taint_hdr == "1" || taint_hdr.eq_ignore_ascii_case("true") {
            state.server.context().set_tainted(true);
        } else if taint_hdr == "0" || taint_hdr.eq_ignore_ascii_case("false") {
            state.server.context().set_tainted(false);
        }
    }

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

    match state.server.handle_request(request).await {
        Some(resp) => (StatusCode::OK, Json(resp)).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}
