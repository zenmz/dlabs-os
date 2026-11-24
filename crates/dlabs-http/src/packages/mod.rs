//! Package registry HTTP endpoints (`/api/plugins`, `/api/widgets`) and manifest reader.

pub mod manifest;

use crate::message::ApiError;
use crate::router::AppState;
use crate::static_files::serve_static_file;
use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use manifest::scan_raw_manifests_in_dir;
use serde_json::{Value, json};
use std::path::Path;

fn enrich_manifest(mut m: Value, package_kind: &str) -> Value {
    if let Some(slug) = m.get("slug").and_then(Value::as_str).map(|s| s.to_string()) {
        if let Some(dist) = m
            .get("frontend")
            .and_then(|f| f.get("dist"))
            .and_then(Value::as_str)
        {
            let norm = dist.strip_prefix("frontend/").unwrap_or(dist);
            m["bundle_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        }
        if let Some(css) = m
            .get("frontend")
            .and_then(|f| f.get("css"))
            .and_then(Value::as_str)
        {
            let norm = css.strip_prefix("frontend/").unwrap_or(css);
            m["css_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        }
        if let Some(cards) = m
            .get("frontend")
            .and_then(|f| f.get("cards"))
            .and_then(Value::as_str)
        {
            let norm = cards.strip_prefix("frontend/").unwrap_or(cards);
            m["cards_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        }
    }
    m
}

fn find_package_folder(parent_dir: &Path, slug: &str) -> Option<String> {
    let Ok(entries) = std::fs::read_dir(parent_dir) else {
        return None;
    };

    for entry in entries.flatten() {
        if !entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let manifest_path = entry.path().join("manifest.json");
        if let Ok(content) = std::fs::read_to_string(&manifest_path)
            && let Ok(val) = serde_json::from_str::<Value>(&content)
            && let Some(s) = val.get("slug").and_then(Value::as_str)
            && s.eq_ignore_ascii_case(slug)
        {
            return Some(folder_name);
        }
        if folder_name.eq_ignore_ascii_case(slug) {
            return Some(folder_name);
        }
    }

    None
}

/// Returns all installed plugins for the desktop dock (`GET /api/plugins`).
/// Packages with `headless: true` are excluded, matching Laravel's `PluginManager::all()`.
pub async fn list_plugins(State(state): State<AppState>) -> Response {
    let workspace_root = state.workspace_root();
    let plugins_dir = workspace_root.join("plugins");

    let raw_manifests = scan_raw_manifests_in_dir(&plugins_dir);

    // Filter out headless: true and enrich with prebuilt frontend URLs
    let filtered: Vec<Value> = raw_manifests
        .into_iter()
        .filter(|m| !m.get("headless").and_then(Value::as_bool).unwrap_or(false))
        .map(|m| enrich_manifest(m, "plugins"))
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
            return (StatusCode::OK, Json(enrich_manifest(m, "plugins"))).into_response();
        }
    }

    ApiError::NotFound("Package not found".to_string()).into_response()
}

/// Serves a static file from a plugin's frontend directory (`GET /api/plugins/{slug}/frontend/{*path}`).
pub async fn serve_plugin_frontend(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    let workspace_root = state.workspace_root();
    let plugins_dir = workspace_root.join("plugins");

    if let Some(folder) = find_package_folder(&plugins_dir, &slug) {
        let frontend_dir = plugins_dir.join(folder).join("frontend");
        return serve_static_file(&frontend_dir, &path, false).await;
    }

    ApiError::NotFound("Package not found".to_string()).into_response()
}

/// Returns all installed widgets (`GET /api/widgets`).
pub async fn list_widgets(State(state): State<AppState>) -> Response {
    let workspace_root = state.workspace_root();
    let widgets_dir = workspace_root.join("widgets");
    let manifests = scan_raw_manifests_in_dir(&widgets_dir);

    let enriched: Vec<Value> = manifests
        .into_iter()
        .map(|m| enrich_manifest(m, "widgets"))
        .collect();

    (StatusCode::OK, Json(enriched)).into_response()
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
            return (StatusCode::OK, Json(enrich_manifest(m, "widgets"))).into_response();
        }
    }

    ApiError::NotFound("Widget not found".to_string()).into_response()
}

/// Serves a static file from a widget's frontend directory (`GET /api/widgets/{slug}/frontend/{*path}`).
pub async fn serve_widget_frontend(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    let workspace_root = state.workspace_root();
    let widgets_dir = workspace_root.join("widgets");

    if let Some(folder) = find_package_folder(&widgets_dir, &slug) {
        let frontend_dir = widgets_dir.join(folder).join("frontend");
        return serve_static_file(&frontend_dir, &path, false).await;
    }

    ApiError::NotFound("Widget not found".to_string()).into_response()
}
