//! Application routing and strangler dispatch.

use crate::ai_routes;
use crate::health::check_health;
use crate::licensing_routes;
use crate::locale::{ResolvedLocale, locale_negotiation_middleware};
use crate::lock;
use crate::origin::verify_browser_origin;
use crate::p2p_routes;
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
    pub p2p: Arc<dlabs_core::P2pService>,
    pub pairing: Arc<dlabs_core::P2pPairingService>,
    pub handover: Arc<dlabs_core::P2pTaskHandoverService>,
    pub ai_config: Arc<dlabs_core::AiConfigService>,
    pub ai_one_shot: Arc<dlabs_core::AiOneShotService>,
    pub license_service: Arc<dlabs_licensing::LicenseService>,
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
            p2p: Arc::new(dlabs_core::P2pService::default()),
            pairing: Arc::new(dlabs_core::P2pPairingService::new(Arc::new(dlabs_core::P2pService::default()))),
            handover: Arc::new(dlabs_core::P2pTaskHandoverService::new(
                Arc::new(dlabs_core::P2pService::default()),
                Arc::new(dlabs_core::P2pAgentService::new(Arc::new(dlabs_core::P2pService::default()))),
            )),
            ai_config: Arc::new(dlabs_core::AiConfigService::default()),
            ai_one_shot: Arc::new(dlabs_core::AiOneShotService::new(Arc::new(dlabs_core::AiConfigService::default()))),
            license_service: Arc::new(dlabs_licensing::LicenseService::new(
                dlabs_licensing::TrialService::new("default_machine_id".to_string()),
            )),
        }
    }

    pub fn p2p_service(&self) -> Arc<dlabs_core::P2pService> {
        self.p2p.clone()
    }

    pub fn pairing_service(&self) -> Arc<dlabs_core::P2pPairingService> {
        self.pairing.clone()
    }

    pub fn handover_service(&self) -> Arc<dlabs_core::P2pTaskHandoverService> {
        self.handover.clone()
    }

    pub fn ai_config_service(&self) -> Arc<dlabs_core::AiConfigService> {
        self.ai_config.clone()
    }

    pub fn ai_one_shot_service(&self) -> Arc<dlabs_core::AiOneShotService> {
        self.ai_one_shot.clone()
    }

    pub fn license_service(&self) -> Arc<dlabs_licensing::LicenseService> {
        self.license_service.clone()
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
        .route(
            "/api/plugins/dsystem/items",
            get(crate::packages::dsystem_items),
        )
        .route(
            "/api/plugins/dsystem/rebuild/status",
            get(crate::packages::dsystem_rebuild_status),
        )
        .route(
            "/api/plugins/dsystem/updates",
            get(crate::packages::dsystem_updates),
        )
        .route(
            "/api/plugins/dsystem/updates/settings",
            put(crate::packages::dsystem_updates_settings),
        )
        .route(
            "/api/plugins/dsystem/updates/apply",
            post(crate::packages::dsystem_updates_apply),
        )
        .route(
            "/api/plugins/dsystem/updates/{name}",
            get(crate::packages::dsystem_updates_repo),
        )
        .route(
            "/api/plugins/dsystem/updates/{name}/check",
            post(crate::packages::dsystem_updates_repo),
        )
        .route(
            "/api/plugins/dsystem/mcp",
            get(crate::packages::dsystem_mcp_show).put(crate::packages::dsystem_mcp_update),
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
        // AiChat package dispatch
        .route(
            "/api/ai-chat",
            axum::routing::any(ai_chat_dispatch_handler),
        )
        .route(
            "/api/ai-chat/{*path}",
            axum::routing::any(ai_chat_dispatch_path_handler),
        )
        // P2P Routes
        .route("/api/p2p/info", get(p2p_routes::get_info))
        .route(
            "/api/p2p/contacts",
            get(p2p_routes::list_contacts).post(p2p_routes::add_contact),
        )
        .route(
            "/api/p2p/contacts/{endpoint_id}",
            axum::routing::delete(p2p_routes::remove_contact),
        )
        .route(
            "/api/p2p/contacts/{endpoint_id}/local-name",
            put(p2p_routes::set_local_name),
        )
        .route("/api/p2p/pins", get(p2p_routes::get_pins))
        .route("/api/p2p/pins/{endpoint_id}", put(p2p_routes::set_pin))
        .route("/api/p2p/trust/qr-nonce", post(p2p_routes::issue_trust_qr_nonce))
        .route(
            "/api/p2p/config",
            get(p2p_routes::get_config).put(p2p_routes::update_config),
        )
        .route(
            "/api/p2p/delegate-config",
            get(p2p_routes::get_delegate_config).put(p2p_routes::update_delegate_config),
        )
        .route("/api/p2p/ca/status", get(p2p_routes::get_ca_status))
        .route("/api/p2p/ca/issue", post(p2p_routes::ca_issue))
        .route("/api/p2p/ca/import-cert", post(p2p_routes::ca_import_cert))
        .route(
            "/api/p2p/ca/trust",
            get(p2p_routes::get_ca_trust_list).post(p2p_routes::ca_trust_add),
        )
        .route(
            "/api/p2p/ca/trust/{ca_pubkey}",
            axum::routing::delete(p2p_routes::ca_trust_remove),
        )
        .route(
            "/api/p2p/agent-profile",
            get(p2p_routes::get_agent_profile).put(p2p_routes::update_agent_profile),
        )
        .route("/api/p2p/peer-agents", get(p2p_routes::get_peer_agents))
        .route("/api/p2p/mailbox/diagnostics", get(p2p_routes::get_mailbox_diagnostics))
        .route("/api/p2p/mailbox/compact", post(p2p_routes::mailbox_compact))
        // P2P Pairing
        .route("/api/p2p/pairing/create", post(p2p_routes::pairing_create))
        .route("/api/p2p/pairing/session/{token}", get(p2p_routes::pairing_show))
        .route("/api/p2p/pairing/join", post(p2p_routes::pairing_join))
        .route("/api/p2p/pairing/confirm", post(p2p_routes::pairing_confirm))
        .route("/api/p2p/pairing/cancel", post(p2p_routes::pairing_cancel))
        .route("/api/p2p/pairing/lan-neighbors", get(p2p_routes::pairing_lan_neighbors))
        // Licenses Routes
        .route("/api/licenses/status", get(licensing_routes::get_status))
        .route("/api/licenses/snapshot", post(licensing_routes::create_snapshot))
        .route(
            "/api/licenses/entitlements/{product_id}",
            get(licensing_routes::get_entitlement),
        )
        .route(
            "/api/licenses/decision/{product_id}",
            get(licensing_routes::get_decision),
        )
        .route(
            "/api/licenses/decision/{product_id}/require",
            post(licensing_routes::require_decision),
        )
        .route("/api/licenses/events", get(licensing_routes::get_events))
        // AI Routes
        .route(
            "/api/ai/config",
            get(ai_routes::get_config).put(ai_routes::update_config),
        )
        .route("/api/ai/status", get(ai_routes::get_status))
        .route("/api/ai/one-shot", post(ai_routes::prompt_one_shot))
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

async fn ai_chat_dispatch_handler(State(state): State<AppState>, req: Request) -> Response {
    if let Some(manager) = &state.plugin_manager
        && manager.get_package("ai-chat").await.is_some()
    {
        return manager.dispatch_http("ai-chat", req).await;
    }
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());
    state.forwarder.forward(req, client_ip).await
}

async fn ai_chat_dispatch_path_handler(
    State(state): State<AppState>,
    axum::extract::Path(_path): axum::extract::Path<String>,
    req: Request,
) -> Response {
    if let Some(manager) = &state.plugin_manager
        && manager.get_package("ai-chat").await.is_some()
    {
        return manager.dispatch_http("ai-chat", req).await;
    }
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());
    state.forwarder.forward(req, client_ip).await
}

