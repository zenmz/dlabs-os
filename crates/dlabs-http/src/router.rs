//! Application routing and strangler dispatch.

use crate::health::check_health;
use crate::locale::{ResolvedLocale, locale_negotiation_middleware};
use crate::lock;
use crate::origin::verify_browser_origin;
use crate::preferences;
use crate::request_id::request_id_middleware;
use crate::shell::{render_shell_html, resolve_boot_payload};
use crate::static_files::serve_static_file;
use crate::workspace;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use dlabs_db::DbPool;
use dlabs_i18n::I18n;
use dlabs_legacy::{LegacyForwarder, ModuleState, OwnershipMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Shared application state for DLabsOS HTTP server.
#[derive(Clone)]
pub struct AppState {
    pub forwarder: Arc<LegacyForwarder>,
    pub ownership: Arc<OwnershipMap>,
    pub legacy_port: u16,
    pub force_legacy: Vec<String>,
    pub db_holder: Arc<RwLock<Option<DbPool>>>,
    pub i18n: Arc<I18n>,
    pub workspace_root: PathBuf,
    pub event_bus: Option<Arc<dlabs_events::EventBus>>,
    pub plugin_manager: Option<Arc<dlabs_plugin_host::PluginHostManager>>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("legacy_port", &self.legacy_port)
            .field("force_legacy", &self.force_legacy)
            .field("workspace_root", &self.workspace_root)
            .finish_non_exhaustive()
    }
}

impl AppState {
    /// Constructs a new `AppState` with standard defaults.
    pub fn new(
        forwarder: Arc<LegacyForwarder>,
        ownership: Arc<OwnershipMap>,
        legacy_port: u16,
        force_legacy: Vec<String>,
    ) -> Self {
        Self {
            forwarder,
            ownership,
            legacy_port,
            force_legacy,
            db_holder: Arc::new(RwLock::new(None)),
            i18n: Arc::new(I18n::default()),
            workspace_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            event_bus: None,
            plugin_manager: None,
        }
    }

    /// Sets the optional plugin host manager for WebAssembly package execution.
    #[must_use]
    pub fn with_plugin_manager(
        mut self,
        manager: Arc<dlabs_plugin_host::PluginHostManager>,
    ) -> Self {
        self.plugin_manager = Some(manager);
        self
    }

    /// Sets the optional event bus for broadcasting domain events.
    #[must_use]
    pub fn with_event_bus(mut self, bus: Arc<dlabs_events::EventBus>) -> Self {
        self.event_bus = Some(bus);
        self
    }

    /// Returns the currently active database pool, if any.
    pub async fn pool(&self) -> Option<DbPool> {
        self.db_holder.read().await.clone()
    }

    /// Sets the database pool synchronously.
    #[must_use]
    pub fn with_db_pool(self, pool: DbPool) -> Self {
        Self {
            db_holder: Arc::new(RwLock::new(Some(pool))),
            ..self
        }
    }

    /// Sets a shared dynamic database holder.
    #[must_use]
    pub fn with_db_holder(mut self, holder: Arc<RwLock<Option<DbPool>>>) -> Self {
        self.db_holder = holder;
        self
    }

    /// Sets the workspace root directory for static files and templates.
    #[must_use]
    pub fn with_workspace_root(mut self, root: PathBuf) -> Self {
        self.workspace_root = root;
        self
    }

    pub fn workspace_root(&self) -> &std::path::Path {
        &self.workspace_root
    }
}

/// Constructs the Axum application router with health check, origin guard, request tracking, and strangler reverse proxy.
pub fn create_app(state: AppState) -> Router {
    Router::new()
        .route("/_core/up", get(health_handler))
        .route("/_core/jobs", get(crate::jobs::jobs_admin_handler))
        .route("/", get(shell_handler))
        .route("/build/{*path}", get(build_handler))
        .route("/storage/{*path}", get(storage_handler))
        .route("/favicon.ico", get(favicon_handler))
        .route("/robots.txt", get(robots_handler))
        // Dock Order
        .route(
            "/api/dock-order",
            get(preferences::show_dock_order).put(preferences::update_dock_order),
        )
        // Desktop Icons
        .route(
            "/api/desktop-icons",
            get(preferences::show_desktop_icons).put(preferences::update_desktop_icons),
        )
        // Sidebar Widths
        .route(
            "/api/sidebar-widths",
            get(preferences::show_sidebar_widths).put(preferences::update_sidebar_widths),
        )
        // Widget Layout
        .route(
            "/api/widget-layout",
            get(preferences::show_widget_layout).put(preferences::update_widget_layout),
        )
        // Window Layout
        .route(
            "/api/window-layout",
            get(preferences::show_window_layout).put(preferences::update_window_layout),
        )
        // Desktop Preferences: background, theme, skin, locale
        .route(
            "/api/desktop-preferences/background",
            get(preferences::show_background).put(preferences::update_background),
        )
        .route(
            "/api/desktop-preferences/theme",
            get(preferences::show_theme).put(preferences::update_theme),
        )
        .route(
            "/api/desktop-preferences/skin",
            get(preferences::show_skin).put(preferences::update_skin),
        )
        .route(
            "/api/desktop-preferences/locale",
            get(preferences::show_locale).put(preferences::update_locale),
        )
        // Themes
        .route("/api/themes", get(preferences::list_themes))
        .route("/api/themes/{slug}/css", get(preferences::get_theme_css))
        // Onboarding
        .route(
            "/api/onboarding/complete",
            post(preferences::complete_onboarding),
        )
        // Unsplash proxy
        .route("/api/unsplash/search", get(preferences::search_unsplash))
        .route(
            "/api/unsplash/track-download",
            post(preferences::track_unsplash_download),
        )
        // Greeting widget
        .route("/api/greeting/quip", get(preferences::get_greeting_quip))
        .route(
            "/api/greeting/quip/refresh",
            post(preferences::refresh_greeting_quip),
        )
        // Metrics widget
        .route("/api/metrics/info", get(preferences::get_metrics_info))
        // Lock & PIN
        .route("/api/lock/status", get(lock::get_status))
        .route(
            "/api/lock/pin",
            put(lock::set_pin).delete(lock::disable_pin),
        )
        .route("/api/lock/verify", post(lock::verify_pin))
        .route("/api/lock/idle", put(lock::update_idle))
        .route("/api/lock/presence", post(lock::update_presence))
        // Workspace tasks
        .route(
            "/api/tasks",
            get(workspace::tasks::list_tasks).post(workspace::tasks::store_task),
        )
        .route(
            "/api/tasks/sync-remote",
            post(workspace::tasks::sync_remote_task),
        )
        .route(
            "/api/tasks/{task}",
            get(workspace::tasks::show_task)
                .put(workspace::tasks::update_task)
                .delete(workspace::tasks::destroy_task),
        )
        .route(
            "/api/tasks/{task}/toggle",
            post(workspace::tasks::toggle_task),
        )
        .route(
            "/api/tasks/{task}/delegate",
            post(workspace::tasks::delegate_task),
        )
        // Workspace workflows
        .route(
            "/api/workspace/workflows",
            get(workspace::workflows::list_workflows).post(workspace::workflows::store_workflow),
        )
        .route(
            "/api/workspace/workflows/{uuid}",
            get(workspace::workflows::show_workflow),
        )
        .route(
            "/api/workspace/workflows/{uuid}/advance",
            post(workspace::workflows::advance_workflow),
        )
        .route(
            "/api/workspace/workflows/{uuid}/pause",
            post(workspace::workflows::pause_workflow),
        )
        .route(
            "/api/workspace/workflows/{uuid}/resume",
            post(workspace::workflows::resume_workflow),
        )
        .route(
            "/api/workspace/workflows/{uuid}/artifacts",
            get(workspace::artifacts::list_artifacts).post(workspace::artifacts::store_artifact),
        )
        // Workspace artifacts direct
        .route(
            "/api/workspace/artifacts/{uuid}/download",
            get(workspace::artifacts::download_artifact),
        )
        .route(
            "/api/workspace/artifacts/{uuid}/preview",
            get(workspace::artifacts::preview_artifact),
        )
        // Workspace activities
        .route(
            "/api/workspace/activities",
            get(workspace::activities::list_activities),
        )
        .route(
            "/api/workspace/activities/{uuid}",
            get(workspace::activities::get_activity),
        )
        // Workspace system
        .route(
            "/api/workspace/system/daemons",
            get(workspace::system::list_daemons),
        )
        .route(
            "/api/workspace/system/daemons/{slug}",
            get(workspace::system::get_daemon),
        )
        .route(
            "/api/workspace/system/daemons/{slug}/logs",
            get(workspace::system::daemon_logs),
        )
        .route(
            "/api/workspace/system/daemons/{slug}/action",
            post(workspace::system::daemon_action),
        )
        .route(
            "/api/workspace/system/metrics",
            get(workspace::system::system_metrics),
        )
        // Package registry and static frontend assets
        .route("/api/plugins", get(crate::packages::list_plugins))
        .route("/api/plugins/{slug}", get(crate::packages::show_plugin))
        .route(
            "/api/plugins/{slug}/frontend/{*path}",
            get(crate::packages::serve_plugin_frontend),
        )
        .route("/api/widgets", get(crate::packages::list_widgets))
        .route("/api/widgets/{slug}", get(crate::packages::show_widget))
        .route(
            "/api/widgets/{slug}/frontend/{*path}",
            get(crate::packages::serve_widget_frontend),
        )
        // Package installer endpoints
        .route(
            "/api/packages/inspect",
            post(crate::packages::inspect_package),
        )
        .route(
            "/api/packages/install",
            post(crate::packages::install_package),
        )
        .route(
            "/api/packages/uninstall",
            post(crate::packages::uninstall_package),
        )
        // DSystem backward-compatible aliases
        .route(
            "/api/plugins/dsystem/inspect",
            post(crate::packages::inspect_package),
        )
        .route(
            "/api/plugins/dsystem/install",
            post(crate::packages::install_package),
        )
        .route(
            "/api/plugins/dsystem/uninstall",
            post(crate::packages::uninstall_package),
        )
        // Dynamic plugin package dispatch
        .route(
            "/api/plugins/{slug}",
            axum::routing::any(plugin_dispatch_handler),
        )
        .route(
            "/api/plugins/{slug}/{*path}",
            axum::routing::any(plugin_dispatch_path_handler),
        )
        .fallback(fallback_handler)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            ownership_guard,
        ))
        .layer(axum::middleware::from_fn(verify_browser_origin))
        .layer(axum::middleware::from_fn(locale_negotiation_middleware))
        .layer(axum::middleware::from_fn(request_id_middleware))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .with_state(state)
}

async fn health_handler(State(state): State<AppState>) -> impl axum::response::IntoResponse {
    check_health(state.legacy_port).await
}

async fn ownership_guard(
    State(state): State<AppState>,
    req: Request,
    next: axum::middleware::Next,
) -> Response {
    let path = req.uri().path();
    if path == "/_core/up" || path.starts_with("/_core/") {
        return next.run(req).await;
    }

    let method = req.method().as_str();
    let resolution = state.ownership.resolve(method, path, &state.force_legacy);

    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    next.run(req).await
}

async fn shell_handler(State(state): State<AppState>, req: Request) -> Response {
    let locale = req
        .extensions()
        .get::<ResolvedLocale>()
        .map(|l| l.0.as_str())
        .unwrap_or("en");

    let pool = state.pool().await;
    let boot = resolve_boot_payload(pool.as_ref(), locale).await;

    let host = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let base_url = if host.is_empty() {
        String::new()
    } else {
        format!("http://{host}")
    };

    let html = render_shell_html(&state.workspace_root, &boot, &base_url);
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=UTF-8")],
        html,
    )
        .into_response()
}

async fn build_handler(
    State(state): State<AppState>,
    axum::extract::Path(path): axum::extract::Path<String>,
) -> Response {
    let build_dir = state.workspace_root.join("public/build");
    let is_immutable = path.starts_with("assets/");
    serve_static_file(&build_dir, &path, is_immutable).await
}

async fn storage_handler(
    State(state): State<AppState>,
    axum::extract::Path(path): axum::extract::Path<String>,
) -> Response {
    let storage_dir = state.workspace_root.join("storage/app/public");
    serve_static_file(&storage_dir, &path, false).await
}

async fn favicon_handler(State(state): State<AppState>) -> Response {
    let public_dir = state.workspace_root.join("public");
    serve_static_file(&public_dir, "favicon.ico", false).await
}

async fn robots_handler(State(state): State<AppState>) -> Response {
    let public_dir = state.workspace_root.join("public");
    serve_static_file(&public_dir, "robots.txt", false).await
}

async fn fallback_handler(State(state): State<AppState>, req: Request) -> Response {
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());

    state.forwarder.forward(req, client_ip).await
}

async fn plugin_dispatch_handler(
    State(state): State<AppState>,
    axum::extract::Path(slug): axum::extract::Path<String>,
    req: Request,
) -> Response {
    if let Some(manager) = &state.plugin_manager
        && manager.get_package(&slug).await.is_some()
    {
        return manager.dispatch_http(&slug, req).await;
    }
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());
    state.forwarder.forward(req, client_ip).await
}

async fn plugin_dispatch_path_handler(
    State(state): State<AppState>,
    axum::extract::Path((slug, _path)): axum::extract::Path<(String, String)>,
    req: Request,
) -> Response {
    if let Some(manager) = &state.plugin_manager
        && manager.get_package(&slug).await.is_some()
    {
        return manager.dispatch_http(&slug, req).await;
    }
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());
    state.forwarder.forward(req, client_ip).await
}

