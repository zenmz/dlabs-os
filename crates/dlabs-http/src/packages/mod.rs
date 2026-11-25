//! Package registry HTTP endpoints (`/api/plugins`, `/api/widgets`) and manifest reader.

pub mod manifest;

use crate::message::ApiError;
use crate::router::AppState;
use crate::static_files::serve_static_file;
use axum::Json;
use axum::extract::{FromRequest, Multipart, Path as AxumPath, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_plugin_host::installer::{InstallOptions, PackageError, PackageInstaller};
use manifest::scan_raw_manifests_in_dir;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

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

struct IncomingPackage {
    path: PathBuf,
    _temp: Option<NamedTempFile>,
    consent: bool,
    force: bool,
}

#[derive(Debug, Deserialize)]
struct JsonPackagePayload {
    path: Option<String>,
    consent: Option<bool>,
    force: Option<bool>,
}

async fn extract_package_payload(
    state: &AppState,
    req: Request,
) -> Result<IncomingPackage, (StatusCode, Json<Value>)> {
    let content_type = req
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if content_type.starts_with("multipart/form-data") {
        let mut multipart = Multipart::from_request(req, state).await.map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "message": format!("Invalid multipart form: {e}") })),
            )
        })?;

        let mut temp_file = tempfile::Builder::new()
            .suffix(".dlpkg")
            .tempfile()
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "ok": false, "message": format!("Failed to create temporary file: {e}") })),
                )
            })?;

        let mut consent = false;
        let mut force = false;
        let mut file_received = false;

        while let Ok(Some(field)) = multipart.next_field().await {
            let name = field.name().unwrap_or("").to_string();
            if name == "package" || name == "file" || name == "archive" {
                let data = field.bytes().await.map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "ok": false, "message": format!("Failed to read file field: {e}") })),
                    )
                })?;
                temp_file.write_all(&data).map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "ok": false, "message": format!("Failed to write temporary archive: {e}") })),
                    )
                })?;
                file_received = true;
            } else if name == "consent" {
                let text = field.text().await.unwrap_or_default();
                consent = text == "true" || text == "1";
            } else if name == "force" {
                let text = field.text().await.unwrap_or_default();
                force = text == "true" || text == "1";
            }
        }

        if !file_received {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "message": "Missing 'package' file in upload" })),
            ));
        }

        let temp_path = temp_file.path().to_path_buf();
        Ok(IncomingPackage {
            path: temp_path,
            _temp: Some(temp_file),
            consent,
            force,
        })
    } else {
        let bytes = axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024)
            .await
            .map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "message": format!("Failed to read request body: {e}") })),
                )
            })?;

        let payload: JsonPackagePayload = serde_json::from_slice(&bytes).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "message": format!("Invalid JSON request: {e}") })),
            )
        })?;

        let path_str = payload.path.ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "message": "Missing 'path' parameter in request" })),
            )
        })?;

        Ok(IncomingPackage {
            path: PathBuf::from(path_str),
            _temp: None,
            consent: payload.consent.unwrap_or(false),
            force: payload.force.unwrap_or(false),
        })
    }
}

/// Inspects a package archive and diffs permissions against installed version (`POST /api/packages/inspect`).
pub async fn inspect_package(State(state): State<AppState>, req: Request) -> Response {
    let pkg = match extract_package_payload(&state, req).await {
        Ok(p) => p,
        Err((status, json)) => return (status, json).into_response(),
    };

    match PackageInstaller::inspect(&pkg.path, state.workspace_root(), "0.1.0") {
        Ok((archive, diff)) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "manifest": archive.manifest,
                "slug": archive.slug,
                "name": archive.name,
                "version": archive.version,
                "backend": archive.backend,
                "is_widget": archive.is_widget,
                "artifact_hash": archive.artifact_hash,
                "manifest_hash": archive.manifest_hash,
                "permissions": archive.permissions,
                "permission_diff": diff,
                "requires_consent": diff.has_new_permissions,
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "message": err.to_string() })),
        )
            .into_response(),
    }
}

/// Atomically installs or upgrades a package archive (`POST /api/packages/install`).
pub async fn install_package(State(state): State<AppState>, req: Request) -> Response {
    let pkg = match extract_package_payload(&state, req).await {
        Ok(p) => p,
        Err((status, json)) => return (status, json).into_response(),
    };

    let opts = InstallOptions {
        force: pkg.force,
        consent_granted: pkg.consent,
        kernel_version: "0.1.0",
        event_bus: state.event_bus.as_ref(),
    };

    match PackageInstaller::install(&pkg.path, state.workspace_root(), opts).await {
        Ok(report) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "type": report.package_type,
                "slug": report.slug,
                "name": report.name,
                "version": report.version,
                "folder": report.folder_name,
                "was_upgrade": report.was_upgrade,
            })),
        )
            .into_response(),
        Err(PackageError::ConsentRequired(diff)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": "consent_required",
                "message": "Package requests new or elevated permissions. Consent is required.",
                "requires_consent": true,
                "permission_diff": diff,
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "message": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct UninstallPayload {
    pub slug: String,
    pub purge: Option<bool>,
    pub force: Option<bool>,
}

/// Uninstalls an installed package (`POST /api/packages/uninstall`).
pub async fn uninstall_package(
    State(state): State<AppState>,
    Json(payload): Json<UninstallPayload>,
) -> Response {
    let purge = payload.purge.unwrap_or(false);
    match PackageInstaller::uninstall(
        &payload.slug,
        state.workspace_root(),
        purge,
        state.event_bus.as_ref(),
    )
    .await
    {
        Ok(report) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "slug": report.slug,
                "folder": report.folder_name,
                "type": report.package_type,
                "data_purged": report.data_purged,
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "message": err.to_string() })),
        )
            .into_response(),
    }
}

/// Returns all installed items with their removable status (`GET /api/plugins/dsystem/items`).
pub async fn dsystem_items(State(state): State<AppState>) -> Response {
    let workspace_root = state.workspace_root();
    let plugins_dir = workspace_root.join("plugins");
    let widgets_dir = workspace_root.join("widgets");

    let raw_plugins = scan_raw_manifests_in_dir(&plugins_dir);
    let plugins: Vec<Value> = raw_plugins
        .into_iter()
        .filter_map(|m| {
            let slug = m.get("slug").and_then(Value::as_str)?.to_string();
            let is_protected = m.get("protected").and_then(Value::as_bool).unwrap_or(false);
            let name = m.get("name").and_then(Value::as_str).unwrap_or(&slug).to_string();
            let desc = m.get("description").and_then(Value::as_str).unwrap_or("").to_string();
            let icon = m.get("icon").and_then(Value::as_str).map(|s| s.to_string());
            let backend = m.get("backend").and_then(Value::as_str).map(|s| s.to_string());
            let folder = find_package_folder(&plugins_dir, &slug).unwrap_or_else(|| slug.clone());
            let has_migrations = plugins_dir.join(&folder).join("database").join("migrations").is_dir();

            Some(json!({
                "type": "plugin",
                "slug": slug,
                "name": name,
                "description": desc,
                "icon": icon,
                "backend": backend,
                "hasMigrations": has_migrations,
                "removable": !is_protected && slug != "dsystem",
            }))
        })
        .collect();

    let raw_widgets = scan_raw_manifests_in_dir(&widgets_dir);
    let widgets: Vec<Value> = raw_widgets
        .into_iter()
        .filter_map(|m| {
            let slug = m.get("slug").and_then(Value::as_str)?.to_string();
            let is_protected = m.get("protected").and_then(Value::as_bool).unwrap_or(false);
            let name = m.get("name").and_then(Value::as_str).unwrap_or(&slug).to_string();
            let desc = m.get("description").and_then(Value::as_str).unwrap_or("").to_string();
            let icon = m.get("icon").and_then(Value::as_str).map(|s| s.to_string());
            let backend = m.get("backend").and_then(Value::as_str).map(|s| s.to_string());
            let folder = find_package_folder(&widgets_dir, &slug).unwrap_or_else(|| slug.clone());
            let has_migrations = widgets_dir.join(&folder).join("database").join("migrations").is_dir();

            Some(json!({
                "type": "widget",
                "slug": slug,
                "name": name,
                "description": desc,
                "icon": icon,
                "backend": backend,
                "hasMigrations": has_migrations,
                "removable": !is_protected,
            }))
        })
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "plugins": plugins,
            "widgets": widgets,
            "self": "dsystem",
        })),
    )
        .into_response()
}

pub async fn dsystem_rebuild_status() -> Response {
    (StatusCode::OK, Json(json!({ "state": "idle" }))).into_response()
}

pub async fn dsystem_updates() -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "repos": ["core", "plugin:DNote", "plugin:DContainer"],
            "auto": false,
            "last_run": Value::Null,
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct DSystemUpdatesSettingsPayload {
    pub auto: bool,
}

pub async fn dsystem_updates_settings(
    Json(payload): Json<DSystemUpdatesSettingsPayload>,
) -> Response {
    (StatusCode::OK, Json(json!({ "auto": payload.auto }))).into_response()
}

pub async fn dsystem_updates_apply() -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "output": "Already up to date."
        })),
    )
        .into_response()
}

pub async fn dsystem_updates_repo(AxumPath(name): AxumPath<String>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "name": name,
            "up_to_date": true,
            "behind": 0,
            "ahead": 0
        })),
    )
        .into_response()
}

pub async fn dsystem_mcp_show() -> Response {
    let tools = json!([
        {
            "name": "dsystem.list_items",
            "title": "List Items",
            "description": "List of widgets & plugins installed in this workspace, with their removable status.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dsystem.rebuild_status",
            "title": "Rebuild Status",
            "description": "Frontend asset rebuild status after a widget/plugin install/uninstall.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dsystem.uninstall",
            "title": "Uninstall",
            "description": "DESTRUKTIF — copot widget/plugin.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": { "type": "string", "enum": ["widget", "plugin"] },
                    "slug": { "type": "string" },
                    "purge": { "type": "boolean" },
                    "confirm": { "type": "boolean" }
                },
                "required": ["type", "slug", "confirm"]
            }
        }
    ]);

    let mcp_url = "http://127.0.0.1:8000/mcp/dlabs";
    let claude_snippet = format!("claude mcp add dlabs {mcp_url}");
    let cursor_config = json!({
        "mcpServers": {
            "dlabs": {
                "url": mcp_url
            }
        }
    });

    (
        StatusCode::OK,
        Json(json!({
            "globalEnabled": true,
            "tools": tools,
            "clients": {
                "serverUrl": mcp_url,
                "hasToken": false,
                "token": "",
                "snippets": {
                    "claudeCode": claude_snippet,
                    "cursorJson": serde_json::to_string_pretty(&cursor_config).unwrap_or_default()
                }
            }
        })),
    )
        .into_response()
}

pub async fn dsystem_mcp_update() -> Response {
    dsystem_mcp_show().await
}

