//! Workspace system health and daemon API handlers (upstream `SystemHealthController`).

use crate::router::AppState;
use crate::workspace::activities::log_activity;
use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::collections::HashMap;

pub async fn list_daemons(State(state): State<AppState>) -> Response {
    (StatusCode::OK, Json(state.daemon_health().get_daemons_status().await)).into_response()
}

pub async fn get_daemon(State(state): State<AppState>, AxumPath(slug): AxumPath<String>) -> Response {
    match state.daemon_health().get_daemon_detail(&slug).await {
        Ok(Some(unit)) => (StatusCode::OK, Json(unit)).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": format!("Daemon unit '{slug}' not found") }))).into_response(),
        Err(error) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": error }))).into_response(),
    }
}

/// Runs a control action and records the audit trail (`daemon_{action}ed`).
pub async fn execute_action(
    state: &AppState,
    slug: &str,
    action: &str,
    reason: Option<&str>,
    actor_type: &str,
    actor_name: &str,
) -> Result<Value, String> {
    let result = state.daemon_health().execute_action(slug, action).await?;
    if let Some(pool) = state.pool().await {
        let summary = format!(
            "Daemon {slug} received command '{action}' from {actor_name}{}",
            reason.map(|r| format!(" (Reason: {r})")).unwrap_or_default()
        );
        log_activity(
            &pool,
            &format!("daemon_{action}ed"),
            "daemon",
            None,
            Some(slug),
            actor_type,
            actor_name,
            &summary,
            Some(&json!({
                "slug": slug,
                "action": action,
                "reason": reason,
                "status_after": result.get("status").cloned().unwrap_or_else(|| json!("unknown")),
                "pid_after": result.get("pid").cloned().unwrap_or(Value::Null),
            })),
            if matches!(action, "restart" | "stop") { "warning" } else { "info" },
        )
        .await;
    }
    Ok(result)
}

pub async fn daemon_action(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("restart");
    let reason = payload.get("reason").and_then(Value::as_str);
    match execute_action(&state, &slug, action, reason, "user", "Desktop User").await {
        Ok(result) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "message": format!("Action '{action}' sent to daemon '{slug}'"),
                "result": result,
            })),
        )
            .into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": error }))).into_response(),
    }
}

pub async fn daemon_logs(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let tail = params.get("tail").and_then(|t| t.parse::<i64>().ok()).unwrap_or(200).clamp(10, 1000);
    match state.daemon_health().get_daemon_logs(&slug, usize::try_from(tail).unwrap_or(200)).await {
        Ok(lines) => (StatusCode::OK, Json(json!({ "slug": slug, "tail": tail, "lines": lines }))).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response(),
    }
}

pub async fn system_metrics(State(state): State<AppState>) -> Response {
    (StatusCode::OK, Json(state.daemon_health().get_system_metrics())).into_response()
}
