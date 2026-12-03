//! Package registry HTTP endpoints (`/api/plugins`, `/api/widgets`) and manifest reader.

pub mod manifest;

use crate::message::ApiError;
use crate::router::AppState;
use crate::static_files::serve_static_file;
use axum::Json;
use axum::extract::{FromRequest, Multipart, Path as AxumPath, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_config::PackageRoots;
use dlabs_plugin_host::installer::{InstallOptions, PackageArchive, PackageError, PackageInstaller};
use manifest::scan_raw_packages;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

fn enrich_manifest(mut m: Value, package_kind: &str, package_dir: Option<&Path>, roots: PackageRoots<'_>) -> Value {
    let trusted_protected = package_dir.is_some_and(|dir| roots.in_bundle(dir))
        && m.get("protected") == Some(&Value::Bool(true));
    if let Some(obj) = m.as_object_mut() {
        obj.insert("protected".to_string(), json!(trusted_protected));
    }
    if let Some(slug) = m.get("slug").and_then(Value::as_str).map(|s| s.to_string()) {
        if let Some(dist) = m.get("frontend").and_then(|f| f.get("dist")).and_then(Value::as_str) {
            let norm = dist.strip_prefix("frontend/").unwrap_or(dist);
            m["bundle_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        } else if package_dir.is_some_and(|dir| dir.join("frontend/dist/main.js").is_file()) {
            m["bundle_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/dist/main.js"));
        }
        if let Some(css) = m.get("frontend").and_then(|f| f.get("css")).and_then(Value::as_str) {
            let norm = css.strip_prefix("frontend/").unwrap_or(css);
            m["css_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        } else if package_dir.is_some_and(|dir| dir.join("frontend/dist/style.css").is_file()) {
            m["css_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/dist/style.css"));
        }
        if let Some(cards) = m.get("frontend").and_then(|f| f.get("cards")).and_then(Value::as_str) {
            let norm = cards.strip_prefix("frontend/").unwrap_or(cards);
            m["cards_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/{norm}"));
        } else if package_dir.is_some_and(|dir| dir.join("frontend/dist/cards.js").is_file()) {
            m["cards_url"] = json!(format!("/api/{package_kind}/{slug}/frontend/dist/cards.js"));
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

/// Directory of the `kind` package with this slug (or folder name) in any root, bundle first.
fn find_package_dir(roots: PackageRoots<'_>, kind: &str, slug: &str) -> Option<PathBuf> {
    roots
        .kind_dirs(kind)
        .find_map(|parent| find_package_folder(&parent, slug).map(|folder| parent.join(folder)))
}

fn list_manifests(state: &AppState, kind: &str) -> Vec<(PathBuf, Value)> {
    scan_raw_packages(state.package_roots(), kind)
}

fn show_manifest(state: &AppState, kind: &str, slug: &str) -> Option<Value> {
    let roots = state.package_roots();
    list_manifests(state, kind)
        .into_iter()
        .find(|(_, m)| m.get("slug").and_then(Value::as_str) == Some(slug))
        .map(|(dir, m)| enrich_manifest(m, kind, Some(&dir), roots))
}

async fn serve_frontend(state: &AppState, kind: &str, slug: &str, path: &str) -> Option<Response> {
    let package_dir = find_package_dir(state.package_roots(), kind, slug)?;
    Some(serve_static_file(&package_dir.join("frontend"), path, false).await)
}

/// Serves a package's bundled storefront images (`GET /api/{kind}/{slug}/public/images/{*path}`), image files only:
/// a guest cannot read its own package directory, so the catalog links here.
pub async fn serve_plugin_image(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    serve_package_image(&state, "plugins", &slug, &path).await
}

/// `GET /api/widgets/{slug}/public/images/{*path}`: the widget equivalent of [`serve_plugin_image`].
pub async fn serve_widget_image(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    serve_package_image(&state, "widgets", &slug, &path).await
}

async fn serve_package_image(state: &AppState, kind: &str, slug: &str, path: &str) -> Response {
    if !crate::packages::manifest::image_filename(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(package_dir) = find_package_dir(state.package_roots(), kind, slug) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    serve_static_file(&package_dir.join("public/images"), path, false).await
}

/// Returns all installed plugins for the desktop dock (`GET /api/plugins`).
/// Packages with `headless: true` are excluded, matching Laravel's `PluginManager::all()`.
pub async fn list_plugins(State(state): State<AppState>) -> Response {
    let roots = state.package_roots();
    // Filter out headless: true and enrich with prebuilt frontend URLs
    let filtered: Vec<Value> = list_manifests(&state, "plugins")
        .into_iter()
        .filter(|(_, m)| !m.get("headless").and_then(Value::as_bool).unwrap_or(false))
        .map(|(dir, m)| enrich_manifest(m, "plugins", Some(&dir), roots))
        .collect();

    (StatusCode::OK, Json(filtered)).into_response()
}

/// Returns a specific plugin manifest (`GET /api/plugins/{slug}`).
pub async fn show_plugin(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    match show_manifest(&state, "plugins", &slug) {
        Some(manifest) => (StatusCode::OK, Json(manifest)).into_response(),
        None => ApiError::NotFound("Package not found".to_string()).into_response(),
    }
}

/// Serves a static file from a plugin's frontend directory (`GET /api/plugins/{slug}/frontend/{*path}`).
pub async fn serve_plugin_frontend(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    match serve_frontend(&state, "plugins", &slug, &path).await {
        Some(response) => response,
        None => ApiError::NotFound("Package not found".to_string()).into_response(),
    }
}

/// Returns all installed widgets (`GET /api/widgets`).
pub async fn list_widgets(State(state): State<AppState>) -> Response {
    let roots = state.package_roots();
    let enriched: Vec<Value> = list_manifests(&state, "widgets")
        .into_iter()
        .map(|(dir, m)| enrich_manifest(m, "widgets", Some(&dir), roots))
        .collect();

    (StatusCode::OK, Json(enriched)).into_response()
}

/// Returns a specific widget manifest (`GET /api/widgets/{slug}`).
pub async fn show_widget(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    match show_manifest(&state, "widgets", &slug) {
        Some(manifest) => (StatusCode::OK, Json(manifest)).into_response(),
        None => ApiError::NotFound("Widget not found".to_string()).into_response(),
    }
}

/// Serves a static file from a widget's frontend directory (`GET /api/widgets/{slug}/frontend/{*path}`).
pub async fn serve_widget_frontend(
    State(state): State<AppState>,
    AxumPath((slug, path)): AxumPath<(String, String)>,
) -> Response {
    match serve_frontend(&state, "widgets", &slug, &path).await {
        Some(response) => response,
        None => ApiError::NotFound("Widget not found".to_string()).into_response(),
    }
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

fn request_locale(req: &Request) -> String {
    req.extensions()
        .get::<crate::locale::ResolvedLocale>()
        .map_or_else(|| "en".to_string(), |l| l.0.clone())
}

/// Packager failures surface as the translatable `dsystem::errors.install_failed` with the raw reason.
fn install_error(state: &AppState, locale: &str, reason: String) -> Response {
    const KEY: &str = "dsystem::errors.install_failed";
    let message = state.i18n.translate_or_key(
        KEY,
        &std::collections::BTreeMap::from([("reason".to_string(), reason.clone())]),
        locale,
    );
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "ok": false, "key": KEY, "message": message, "params": { "reason": reason } })),
    )
        .into_response()
}

fn manifest_sdk(manifest: &Value) -> Option<String> {
    manifest.get("sdk").and_then(Value::as_str).map(str::to_string)
}

/// Why the archive cannot run on this node (kernel range, SDK range, unknown permissions), if at all.
fn incompatibility(state: &AppState, locale: &str, archive: &PackageArchive) -> Option<String> {
    if let Err(err) = archive.verify_compat(dlabs_plugin_host::CURRENT_KERNEL_VERSION) {
        return Some(err.to_string());
    }
    let (key, params) = dlabs_plugin_host::sdk::incompatibility(&archive.manifest, dlabs_plugin_host::sdk::SDK_VERSION)?;
    let params = params.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    Some(state.i18n.translate_or_key(key, &params, locale))
}

/// What an uploaded package is and may do before install (`POST /api/packages/inspect`).
pub async fn inspect_package(State(state): State<AppState>, req: Request) -> Response {
    let locale = request_locale(&req);
    let pkg = match extract_package_payload(&state, req).await {
        Ok(p) => p,
        Err((status, json)) => return (status, json).into_response(),
    };

    let archive = match PackageArchive::open(&pkg.path) {
        Ok(a) => a,
        Err(err) => return install_error(&state, &locale, err.to_string()),
    };
    let reason = incompatibility(&state, &locale, &archive);

    let diff = if reason.is_none() {
        match PackageInstaller::inspect(&pkg.path, state.package_roots(), dlabs_plugin_host::CURRENT_KERNEL_VERSION) {
            Ok((_, diff)) => Some(diff),
            Err(err) => return install_error(&state, &locale, err.to_string()),
        }
    } else {
        None
    };

    let installed = PackageInstaller::find_installed_manifest(state.package_roots(), &archive.slug);
    let before = installed.as_ref().map(dlabs_plugin_host::sdk::granted);
    let permissions: Vec<Value> = dlabs_plugin_host::sdk::declared(&archive.manifest)
        .into_iter()
        .map(|name| {
            let label = dlabs_plugin_host::sdk::label(&state.i18n, &name, &locale);
            let new = before.as_ref().is_some_and(|b| !b.legacy && !b.has(&name));
            json!({ "name": name, "label": label, "new": new })
        })
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "slug": archive.slug,
            "name": archive.name,
            "version": archive.version,
            "kind": if archive.is_widget { "widget" } else { "plugin" },
            "sdk": manifest_sdk(&archive.manifest),
            "compatible": reason.is_none(),
            "reason": reason,
            "installed_version": installed.as_ref().and_then(|m| m.get("version")).cloned().unwrap_or(Value::Null),
            "installed": installed.is_some(),
            "permissions": permissions,
            "requires_consent": diff.as_ref().is_some_and(|d| d.has_new_permissions),
            "permission_diff": diff,
        })),
    )
        .into_response()
}

/// Atomically installs or upgrades a package archive (`POST /api/packages/install`).
pub async fn install_package(State(state): State<AppState>, req: Request) -> Response {
    let locale = request_locale(&req);
    let pkg = match extract_package_payload(&state, req).await {
        Ok(p) => p,
        Err((status, json)) => return (status, json).into_response(),
    };

    match PackageArchive::open(&pkg.path) {
        Ok(archive) => {
            if let Some(reason) = incompatibility(&state, &locale, &archive) {
                return install_error(&state, &locale, reason);
            }
        }
        Err(err) => return install_error(&state, &locale, err.to_string()),
    }

    let packages_dir = state.config.packages_data_dir();
    let opts = InstallOptions {
        force: pkg.force,
        consent_granted: pkg.consent,
        kernel_version: dlabs_plugin_host::CURRENT_KERNEL_VERSION,
        packages_dir: &packages_dir,
    };

    match PackageInstaller::install(&pkg.path, state.package_roots(), opts).await {
        Ok(report) => {
            let mut backend_loaded = false;
            if let Some(manager) = &state.plugin_manager {
                let kind = if report.package_type == "widget" { "widgets" } else { "plugins" };
                let package_dir = state.package_roots().installed.join(kind).join(&report.folder_name);
                match crate::plugin_runtime::load_package_backend(manager, &package_dir).await {
                    Ok(Some(_)) => backend_loaded = true,
                    // The new version ships no backend: the old wasm must stop answering for it.
                    Ok(None) if report.was_upgrade => {
                        manager.unload_package(&report.slug).await;
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!(slug = %report.slug, %error, "Installed package backend failed to load"),
                }
                publish_plugin_changed(&state, &report.slug, if report.was_upgrade { "updated" } else { "installed" }).await;
            }
            state.package_refresh.notify_one();
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "type": report.package_type,
                    "slug": report.slug,
                    "name": report.name,
                    "version": report.version,
                    "folder": report.folder_name,
                    "was_upgrade": report.was_upgrade,
                    "backend_loaded": backend_loaded,
                })),
            )
                .into_response()
        }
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
        Err(err) => install_error(&state, &locale, err.to_string()),
    }
}

async fn publish_plugin_changed(state: &AppState, slug: &str, action: &str) {
    if let Some(bus) = &state.event_bus {
        bus.publish(dlabs_events::PluginChanged { plugin_id: slug.to_string(), action: action.to_string() })
            .await;
    }
}

/// Rescans the package roots and reloads the runtime in place (`POST /api/packages/reload`).
pub async fn reload_packages(State(state): State<AppState>) -> Response {
    let Some(manager) = state.plugin_manager.clone() else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "ok": false, "error": "plugin_host_inactive" })))
            .into_response();
    };
    let mut wanted: Vec<(String, std::path::PathBuf)> = Vec::new();
    for kind in ["plugins", "widgets"] {
        for (dir, value) in scan_raw_packages(state.package_roots(), kind) {
            if let Some(slug) = value.get("slug").and_then(Value::as_str) {
                wanted.push((slug.to_string(), dir));
            }
        }
    }
    let wanted_slugs: std::collections::HashSet<String> = wanted.iter().map(|(slug, _)| slug.clone()).collect();
    let mut loaded = Vec::new();
    let mut unloaded = Vec::new();
    let mut failed = Vec::new();
    for (slug, dir) in &wanted {
        if manager.get_package(slug).await.is_some() {
            continue;
        }
        match crate::plugin_runtime::load_package_backend(&manager, dir).await {
            Ok(Some(_)) => loaded.push(slug.clone()),
            Ok(None) => {}
            Err(error) => failed.push(json!({ "slug": slug, "error": error })),
        }
    }
    for pkg in manager.loaded_packages().await {
        if !wanted_slugs.contains(&pkg.slug) && manager.unload_package(&pkg.slug).await {
            unloaded.push(pkg.slug.clone());
        }
    }
    state.package_refresh.notify_one();
    // One event per changed slug: subscribers (MCP tools, skill lists) act on the slug, not on "something changed".
    for slug in &loaded {
        publish_plugin_changed(&state, slug, "installed").await;
    }
    for slug in &unloaded {
        publish_plugin_changed(&state, slug, "uninstalled").await;
    }
    (StatusCode::OK, Json(json!({ "ok": failed.is_empty(), "loaded": loaded, "unloaded": unloaded, "failed": failed })))
        .into_response()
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
    match PackageInstaller::uninstall(&payload.slug, state.package_roots(), &state.config.packages_data_dir(), purge).await
    {
        Ok(report) => {
            if let Some(manager) = &state.plugin_manager {
                manager.unload_package(&report.slug).await;
                let _ = manager.drop_doc_topics(&report.slug).await;
            } else if let Some(pool) = state.pool().await.as_ref() {
                let _ = dlabs_plugin_host::capabilities::p2p::drop_doc_topics_in_db(pool.inner(), &report.slug).await;
            }
            publish_plugin_changed(&state, &report.slug, "uninstalled").await;
            state.package_refresh.notify_one();
            // A widget's or plugin's saved layout entries die with it on uninstall.
            if let Some(pool) = state.pool().await.as_ref() {
                if report.package_type == "widget" {
                    crate::preferences::remove_widget_layout_entries(pool, &report.slug).await;
                } else if report.package_type == "plugin" {
                    crate::preferences::remove_window_layout_entries(&state, pool, &report.slug).await;
                }
            }
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "slug": report.slug,
                    "folder": report.folder_name,
                    "type": report.package_type,
                    "data_purged": report.data_purged,
                })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "message": err.to_string() })),
        )
            .into_response(),
    }
}

/// DSystem rows for every `kind` package; built-ins (shipped or `protected`) are not removable.
fn dsystem_rows(roots: PackageRoots<'_>, kind: &str, package_type: &str) -> Vec<Value> {
    scan_raw_packages(roots, kind)
        .into_iter()
        .filter_map(|(dir, m)| {
            let slug = m.get("slug").and_then(Value::as_str)?;
            let name = m.get("name").and_then(Value::as_str).unwrap_or(slug);
            let desc = m.get("description").and_then(Value::as_str).unwrap_or("");
            let has_migrations = dir.join("database").join("migrations").is_dir();
            let removable = !roots.is_builtin(&dir, &m) && slug != "dsystem";

            Some(json!({
                "type": package_type,
                "slug": slug,
                "name": name,
                "description": desc,
                "icon": m.get("icon").and_then(Value::as_str),
                "backend": m.get("backend").and_then(Value::as_str),
                "hasMigrations": has_migrations,
                "removable": removable,
                "sdk": manifest_sdk(&m),
                "permissions": dlabs_plugin_host::sdk::declared(&m),
            }))
        })
        .collect()
}

/// Returns all installed items with their removable status (`GET /api/plugins/dsystem/items`).
pub async fn dsystem_items(State(state): State<AppState>) -> Response {
    let roots = state.package_roots();
    (
        StatusCode::OK,
        Json(json!({
            "plugins": dsystem_rows(roots, "plugins", "plugin"),
            "widgets": dsystem_rows(roots, "widgets", "widget"),
            "self": "dsystem",
        })),
    )
        .into_response()
}

fn updater(state: &AppState) -> dlabs_core::support::updater::Updater {
    let roots: Vec<std::path::PathBuf> = state.package_roots().roots().map(std::path::Path::to_path_buf).collect();
    dlabs_core::support::updater::Updater::new(dlabs_core::support::updater::repo_inventory(&state.workspace_root, &roots))
}

/// `updater_auto`, on by default: an unattended node should keep itself current.
async fn updates_auto(state: &AppState) -> bool {
    let Some(pool) = state.pool().await else { return true };
    crate::preferences::get_setting_json::<Value>(&pool, dlabs_core::support::updater::AUTO_KEY)
        .await
        .and_then(|v| v.get("auto").and_then(Value::as_bool))
        .unwrap_or(true)
}

/// Update screen skeleton; touches no git so rows render first and each fetches its own state.
pub async fn dsystem_updates(State(state): State<AppState>) -> Response {
    let last_run = match state.pool().await {
        Some(pool) => crate::preferences::get_setting_json::<Value>(&pool, dlabs_core::support::updater::LAST_RUN_KEY).await,
        None => None,
    };
    let mut repos = updater(&state).repos().to_vec();
    let has_core_updater = state.workspace_root.join(".git").exists() || state.desktop_updater.is_some();
    if has_core_updater && !repos.iter().any(|r| r.name == "core") {
        repos.insert(
            0,
            dlabs_core::support::updater::RepoRef {
                name: "core".to_string(),
                path: state.workspace_root.to_string_lossy().into_owned(),
            },
        );
    }
    let body = json!({
        "repos": repos,
        "auto": updates_auto(&state).await,
        "last_run": last_run.filter(Value::is_object),
    });
    (StatusCode::OK, Json(body)).into_response()
}

#[derive(Debug, Deserialize)]
pub struct DSystemUpdatesSettingsPayload {
    pub auto: bool,
}

/// Auto-update switch; manual apply is deliberately not gated.
pub async fn dsystem_updates_settings(
    State(state): State<AppState>,
    Json(payload): Json<DSystemUpdatesSettingsPayload>,
) -> Response {
    if let Some(pool) = state.pool().await
        && let Err(error) = state.set_setting(&pool, dlabs_core::support::updater::AUTO_KEY, &json!({ "auto": payload.auto })).await
    {
        tracing::error!(%error, "Could not store the auto-update switch");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": "Server Error" }))).into_response();
    }
    (StatusCode::OK, Json(json!({ "auto": updates_auto(&state).await }))).into_response()
}

/// Pulls what fast-forwards, then rebuilds: frontend bundle, supervisor manifests, and the backends of pulled packages.
pub async fn dsystem_updates_apply(State(state): State<AppState>) -> Response {
    use dlabs_core::support::updater::{STATE_BEHIND, STATE_SKIPPED, STATE_UPDATED, build_frontend};
    let result = updater(&state).apply(None, false).await;
    let mut lines: Vec<String> = result
        .repos
        .iter()
        .map(|r| match r.state.as_str() {
            s if s == STATE_UPDATED => format!("  {}: pulled {} commits", r.name, r.behind),
            s if s == STATE_BEHIND => format!("  {}: {} commits behind", r.name, r.behind),
            s if s == STATE_SKIPPED => format!("  {}: skipped — {}", r.name, r.reason.clone().unwrap_or_default()),
            _ => format!("  {}: up to date", r.name),
        })
        .collect();

    let mut ok = true;
    let rebuild = if result.changed.is_empty() {
        lines.push("Nothing pulled.".into());
        Value::Null
    } else {
        let mut log = Vec::new();
        if let Err(error) = build_frontend(&state.workspace_root).await {
            ok = false;
            log.push(format!("frontend build failed: {error}"));
        }
        if let Some(runner) = state.daemon_health().runner()
            && let Err(error) = runner.reload().await
        {
            log.push(format!("daemon reload: {error}"));
        }
        if let Some(manager) = &state.plugin_manager {
            for repo in result.repos.iter().filter(|r| r.state == STATE_UPDATED && r.name != "core") {
                if let Err(error) = crate::plugin_runtime::load_package_backend(manager, std::path::Path::new(&repo.path)).await {
                    ok = false;
                    log.push(format!("{}: backend reload failed: {error}", repo.name));
                }
            }
        }
        if result.changed.iter().any(|c| c == "core") {
            log.push("core changed: rebuild and restart dlabs-server to run the new code.".into());
        }
        lines.push(if ok { "Pulled and rebuilt.".into() } else { "Rebuild failed:".into() });
        lines.extend(log.iter().cloned());
        json!({ "ok": ok, "output": log.join("\n") })
    };

    let mut restart_updater: Option<std::sync::Arc<dyn crate::router::DesktopUpdater>> = None;
    if let Some(ref du) = state.desktop_updater
        && !state.workspace_root.join(".git").exists()
    {
        match du.check().await {
            Ok(Some(_)) => {
                lines.push("  core: downloading and applying desktop update...".into());
                match du.apply().await {
                    Ok(installed) => {
                        if installed {
                            lines.push("  core: update installed, restarting...".into());
                            restart_updater = Some(du.clone());
                        }
                    }
                    Err(e) => {
                        ok = false;
                        lines.push(format!("desktop updater failed: {e}"));
                    }
                }
            }
            Ok(None) => {}
            Err(e) => {
                ok = false;
                lines.push(format!("desktop updater check failed: {e}"));
            }
        }
    }

    if let Some(pool) = state.pool().await {
        let record = json!({ "at": crate::workspace::iso_now(), "repos": result.repos, "changed": result.changed, "rebuild": rebuild });
        if let Err(error) = state.set_setting(&pool, dlabs_core::support::updater::LAST_RUN_KEY, &record).await {
            tracing::warn!(%error, "Could not record the update run");
        }
    }
    let response = (StatusCode::OK, Json(json!({ "ok": ok, "output": lines.join("\n") }))).into_response();
    if let Some(du) = restart_updater {
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            du.restart();
        });
    }
    response
}

/// State of ONE repo including its fetch; one screen row = one request.
pub async fn dsystem_updates_repo(State(state): State<AppState>, AxumPath(name): AxumPath<String>) -> Response {
    if name == "core" && !state.workspace_root.join(".git").exists() {
        if let Some(ref du) = state.desktop_updater {
            match du.check().await {
                Ok(Some(info)) => {
                    let status = json!({
                        "name": "core",
                        "path": state.workspace_root.to_string_lossy(),
                        "state": "behind",
                        "behind": 1,
                        "reason": null,
                        "incoming": [format!("v{} available", info.target_version)],
                        "fetched": true,
                    });
                    return (StatusCode::OK, Json(status)).into_response();
                }
                Ok(None) => {
                    let status = json!({
                        "name": "core",
                        "path": state.workspace_root.to_string_lossy(),
                        "state": "current",
                        "behind": 0,
                        "reason": null,
                        "incoming": [],
                        "fetched": true,
                    });
                    return (StatusCode::OK, Json(status)).into_response();
                }
                Err(err) => {
                    let status = json!({
                        "name": "core",
                        "path": state.workspace_root.to_string_lossy(),
                        "state": "skipped",
                        "behind": 0,
                        "reason": format!("desktop updater error: {err}"),
                        "incoming": [],
                        "fetched": false,
                    });
                    return (StatusCode::OK, Json(status)).into_response();
                }
            }
        } else {
            let status = json!({
                "name": "core",
                "path": state.workspace_root.to_string_lossy(),
                "state": "unavailable",
                "behind": 0,
                "reason": "binary installation (no updater available)",
                "incoming": [],
                "fetched": false,
            });
            return (StatusCode::OK, Json(status)).into_response();
        }
    }

    match updater(&state).check_one(&name, true).await {
        Some(status) => (StatusCode::OK, Json(json!(status))).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "message": format!("Repo \"{name}\" is not in this installation.") })))
            .into_response(),
    }
}
