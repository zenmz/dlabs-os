//! Package registry HTTP endpoints (`/api/plugins`, `/api/widgets`) and manifest reader.

pub mod manifest;

use crate::message::ApiError;
use crate::router::AppState;
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use manifest::scan_raw_manifests_in_dir;
use serde_json::Value;

/// Returns all installed plugins for the desktop dock (`GET /api/plugins`).
/// Packages with `headless: true` are excluded, matching Laravel's `PluginManager::all()`.
pub async fn list_plugins(State(state): State<AppState>) -> Response {
    let workspace_root = state.workspace_root();
    let plugins_dir = workspace_root.join("plugins");

    let raw_manifests = scan_raw_manifests_in_dir(&plugins_dir);

    // Filter out headless: true
    let filtered: Vec<Value> = raw_manifests
        .into_iter()
        .filter(|m| {
            !m.get("headless")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .collect();

    (StatusCode::OK, Json(filtered)).into_response()
}

/// Returns a specific plugin manifest (`GET /api/plugins/{slug}`).
pub async fn show_plugin(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    let workspace_root = state.workspace_root();
    let plugins_dir = workspace_root.join("plugins");
    let manifests = scan_raw_manifests_in_dir(&plugins_dir);

    for m in manifests {
        if let Some(s) = m.get("slug").and_then(Value::as_str)
            && s == slug
        {
            return (StatusCode::OK, Json(m)).into_response();
        }
    }

    ApiError::NotFound("Package not found".to_string()).into_response()
}

/// Returns all installed widgets (`GET /api/widgets`).
pub async fn list_widgets(State(state): State<AppState>) -> Response {
    let workspace_root = state.workspace_root();
    let widgets_dir = workspace_root.join("widgets");
    let manifests = scan_raw_manifests_in_dir(&widgets_dir);

    (StatusCode::OK, Json(manifests)).into_response()
}

/// Returns a specific widget manifest (`GET /api/widgets/{slug}`).
pub async fn show_widget(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    let workspace_root = state.workspace_root();
    let widgets_dir = workspace_root.join("widgets");
    let manifests = scan_raw_manifests_in_dir(&widgets_dir);

    for m in manifests {
        if let Some(s) = m.get("slug").and_then(Value::as_str)
            && s == slug
        {
            return (StatusCode::OK, Json(m)).into_response();
        }
    }

    ApiError::NotFound("Widget not found".to_string()).into_response()
}
