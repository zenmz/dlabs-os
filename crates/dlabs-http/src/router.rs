//! Application routing and strangler dispatch.

use crate::ai_routes;
use crate::health::check_health;
use crate::licensing_routes;
use crate::locale::locale_negotiation_middleware;
use crate::lock;
use crate::origin::verify_browser_origin;
use crate::p2p_routes;
use crate::preferences;
use crate::request_id::request_id_middleware;
use crate::shell::shell_handler;
use crate::static_files::serve_static_file;
use crate::workspace;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use dlabs_db::DbPool;
use dlabs_i18n::I18n;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Shared application state for DLabsOS HTTP server.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<dlabs_config::Config>,
    pub db_holder: Arc<RwLock<Option<DbPool>>>,
    pub i18n: Arc<I18n>,
    pub workspace_root: PathBuf,
    pub event_bus: Option<Arc<dlabs_events::EventBus>>,
    pub plugin_manager: Option<Arc<dlabs_plugin_host::PluginHostManager>>,
    pub p2p_node: Option<Arc<dlabs_p2p::P2pHandle>>,
    pub p2p: Arc<dlabs_core::P2pService>,
    pub pairing: Arc<dlabs_core::P2pPairingService>,
    pub daemon_health: Arc<dlabs_core::DaemonHealthService>,
    pub ai_config: Arc<dlabs_core::AiConfigService>,
    pub ai_one_shot: Arc<dlabs_core::AiOneShotService>,
    pub license_service: Arc<dlabs_licensing::LicenseService>,
    pub handover_mailbox: Option<Arc<dyn crate::workspace::workflow_relay::HandoverMailbox>>,
    pub handover_gate: Option<crate::workspace::workflow_relay::HandoverGate>,
    pub broadcaster: Option<Arc<dlabs_realtime::Broadcaster>>,
    pub agent_mesh: Option<Arc<dlabs_agent_mesh::AgentMesh>>,
    pub desktop_updater: Option<Arc<dyn DesktopUpdater>>,
    /// Sources whose blobs must stay pinned in the P2P blob store (upstream `PinnedBlobRegistry`), shared by the sync route and the boot sync.
    pub pinned_blobs: Arc<crate::p2p_pins::PinnedBlobRegistry>,
    /// Wakes the P2P inbound loop after a package loads or unloads, so its frames are drained now instead of on the next tick.
    pub package_refresh: Arc<tokio::sync::Notify>,
    /// Tracks browser tab -> desktop claims in `extend` display mode (upstream `DisplayRegistry`).
    pub display_registry: Arc<crate::display_registry::DisplayRegistry>,
}

/// Integration hook for desktop app updater (e.g. Tauri updater plugin) in non-git checkout environments.
#[async_trait::async_trait]
pub trait DesktopUpdater: Send + Sync {
    async fn check(&self) -> Result<Option<DesktopUpdateInfo>, String>;
    /// Downloads and installs a pending update without restarting; returns `true` if a restart is needed.
    async fn apply(&self) -> Result<bool, String>;
    /// Restarts the desktop application after the HTTP response has been sent.
    fn restart(&self) {}
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DesktopUpdateInfo {
    pub current_version: String,
    pub target_version: String,
    pub body: Option<String>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("workspace_root", &self.workspace_root)
            .finish_non_exhaustive()
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// The persisted AI provider configuration (upstream `Setting 'ai'`), shared with AiChat.
pub const AI_SETTING: &str = "ai";

impl AppState {
    /// Constructs a new `AppState` with standard defaults.
    pub fn new() -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let p2p = Arc::new(dlabs_core::P2pService::default());
        let config = Arc::new(dlabs_config::Config::for_data_dir(cwd.clone()));
        let ai_config = Arc::new(dlabs_core::AiConfigService::default());
        let aichatd = format!("http://127.0.0.1:{}", config.ports.ai_chat);
        Self {
            config,
            db_holder: Arc::new(RwLock::new(None)),
            i18n: Arc::new(I18n::default()),
            workspace_root: cwd.clone(),
            event_bus: None,
            plugin_manager: None,
            p2p_node: None,
            pairing: Arc::new(dlabs_core::P2pPairingService::new(p2p.clone())),
            daemon_health: Arc::new(dlabs_core::DaemonHealthService::new(None, cwd)),
            p2p,
            ai_one_shot: Arc::new(dlabs_core::AiOneShotService::new(ai_config.clone()).with_aichatd(aichatd)),
            ai_config,
            license_service: Arc::new(dlabs_licensing::LicenseService::new(
                crate::licensing_routes::machine_trial_service(),
            )),
            handover_mailbox: None,
            handover_gate: None,
            broadcaster: None,
            agent_mesh: None,
            desktop_updater: None,
            pinned_blobs: Arc::new(crate::p2p_pins::PinnedBlobRegistry::default()),
            package_refresh: Arc::new(tokio::sync::Notify::new()),
            display_registry: Arc::new(crate::display_registry::DisplayRegistry::default()),
        }
    }

    pub fn with_desktop_updater(mut self, updater: Arc<dyn DesktopUpdater>) -> Self {
        self.desktop_updater = Some(updater);
        self
    }
    pub fn with_p2p_node(mut self, node: Arc<dlabs_p2p::P2pHandle>) -> Self {
        self.p2p = Arc::new((*self.p2p).clone().with_endpoint_id(node.endpoint_id().to_string()));
        self.pairing = Arc::new(dlabs_core::P2pPairingService::new(self.p2p.clone()));
        self.p2p_node = Some(node);
        self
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

    /// Sets the in-process realtime broadcaster shared with the WebSocket server.
    #[must_use]
    pub fn with_broadcaster(mut self, broadcaster: Arc<dlabs_realtime::Broadcaster>) -> Self {
        self.broadcaster = Some(broadcaster);
        self
    }

    /// Pushes an event to browser subscribers of `channel`; a no-op when realtime is not running.
    pub async fn broadcast(&self, channel: &str, event: &str, data: &serde_json::Value) {
        if let Some(broadcaster) = &self.broadcaster {
            broadcaster.broadcast(channel, event, data, None).await;
        }
    }

    pub fn p2p_service(&self) -> Arc<dlabs_core::P2pService> {
        self.p2p.clone()
    }

    pub fn pairing_service(&self) -> Arc<dlabs_core::P2pPairingService> {
        self.pairing.clone()
    }

    pub fn daemon_health(&self) -> Arc<dlabs_core::DaemonHealthService> {
        self.daemon_health.clone()
    }

    /// Points daemon health at the supervisor this process runs; without it the node reports no supervisor.
    #[must_use]
    pub fn with_runner(mut self, runner: dlabs_core::RunnerClient) -> Self {
        self.daemon_health = Arc::new(dlabs_core::DaemonHealthService::new(Some(runner), self.workspace_root.clone()));
        self
    }

    /// Adopts the persisted `ai` setting; call once the database is attached.
    pub async fn load_ai_config(&self) {
        if let Some(pool) = self.pool().await {
            let stored = crate::preferences::get_setting_json::<serde_json::Value>(&pool, AI_SETTING).await;
            self.ai_config.load(&stored.unwrap_or(serde_json::Value::Null));
        }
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

    /// Persists a JSON setting and mirrors it into the plugin host so packages read the new value.
    pub async fn set_setting<T: serde::Serialize + ?Sized>(
        &self,
        pool: &DbPool,
        key: &str,
        value: &T,
    ) -> Result<(), sqlx::Error> {
        let raw = crate::preferences::set_setting_json(pool, key, value).await?;
        if key == AI_SETTING {
            self.ai_config.load(&serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null));
        }
        if let Some(manager) = &self.plugin_manager {
            manager.services().settings.write().await.insert(key.to_string(), raw);
        }
        Ok(())
    }

    /// Sets the resolved runtime configuration; also adopts its workspace root and agent runtime port.
    #[must_use]
    pub fn with_config(mut self, config: Arc<dlabs_config::Config>) -> Self {
        self.workspace_root = config.workspace_root.clone();
        let aichatd = format!("http://127.0.0.1:{}", config.ports.ai_chat);
        self.ai_one_shot = Arc::new(dlabs_core::AiOneShotService::new(self.ai_config.clone()).with_aichatd(aichatd));
        self.daemon_health = Arc::new(dlabs_core::DaemonHealthService::new(
            self.daemon_health.runner().cloned(),
            self.workspace_root.clone(),
        ));
        self.config = config;
        self
    }

    /// Sets the optional event bus for broadcasting domain events.
    #[must_use]
    pub fn with_event_bus(mut self, bus: Arc<dlabs_events::EventBus>) -> Self {
        self.event_bus = Some(bus);
        self
    }

    /// Overrides the outgoing `dagent` mailbox transport (defaults to the embedded P2P node).
    #[must_use]
    pub fn with_handover_mailbox(
        mut self,
        mailbox: Arc<dyn crate::workspace::workflow_relay::HandoverMailbox>,
    ) -> Self {
        self.handover_mailbox = Some(mailbox);
        self
    }

    /// Sets the agent-mesh refusal check for inbound legacy handovers; without one every known contact is accepted.
    #[must_use]
    pub fn with_handover_gate(mut self, gate: crate::workspace::workflow_relay::HandoverGate) -> Self {
        self.handover_gate = Some(gate);
        self
    }

    /// Installs the agent mesh served under `/api/agent-mesh` and fed with inbound mesh frames.
    #[must_use]
    pub fn with_agent_mesh(mut self, mesh: Arc<dlabs_agent_mesh::AgentMesh>) -> Self {
        self.agent_mesh = Some(mesh);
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

    /// Shipped bundle root plus the configured writable install root.
    pub fn package_roots(&self) -> dlabs_config::PackageRoots<'_> {
        dlabs_config::PackageRoots::new(
            &self.workspace_root,
            self.config.install_root.as_deref().unwrap_or(&self.workspace_root),
        )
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
        // Window Layout & Multi-Display (extend mode)
        .route(
            "/api/displays/heartbeat",
            post(preferences::heartbeat_display),
        )
        .route(
            "/api/displays/release",
            post(preferences::release_display),
        )
        .route(
            "/api/window-layout",
            get(preferences::show_window_layout).put(preferences::update_window_layout),
        )
        // Desktop Preferences: background, glass, theme, skin, locale, display-mode
        .route(
            "/api/desktop-preferences/background",
            get(preferences::show_background).put(preferences::update_background),
        )
        .route(
            "/api/desktop-preferences/background/upload",
            post(preferences::upload_background),
        )
        .route(
            "/api/desktop-preferences/background/file/{name}",
            get(preferences::background_file),
        )
        .route(
            "/api/desktop-preferences/glass",
            get(preferences::show_glass).put(preferences::update_glass),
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
        .route(
            "/api/desktop-preferences/display-mode",
            get(preferences::show_display_mode).put(preferences::update_display_mode),
        )
        // Themes
        .route("/api/themes", get(preferences::list_themes))
        .route("/api/themes/{slug}/css", get(preferences::get_theme_css))
        // Onboarding
        .route(
            "/api/onboarding/complete",
            post(preferences::complete_onboarding),
        )
        .route(
            "/api/onboarding/tour-seen",
            post(preferences::mark_tour_seen),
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
        // Metrics, battery & AI usage widgets
        .route("/api/metrics/info", get(preferences::get_metrics_info))
        .route("/api/battery", get(preferences::get_battery_info))
        .route("/api/ai-usage", get(preferences::get_ai_usage_info))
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
        // Bundled storefront images: a guest cannot read its package dir, so the catalog links here.
        .route(
            "/api/plugins/{slug}/public/images/{*path}",
            get(crate::packages::serve_plugin_image),
        )
        .route(
            "/api/widgets/{slug}/public/images/{*path}",
            get(crate::packages::serve_widget_image),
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
        .route(
            "/api/packages/reload",
            post(crate::packages::reload_packages),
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
            "/api/plugins/dsystem/reload",
            post(crate::packages::reload_packages),
        )
        .route(
            "/api/plugins/dsystem/items",
            get(crate::packages::dsystem_items),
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
        // Dynamic plugin package dispatch
        .route(
            "/api/plugins/{slug}",
            axum::routing::any(plugin_dispatch_handler),
        )
        .route(
            "/api/plugins/{slug}/{*path}",
            axum::routing::any(plugin_dispatch_path_handler)
                // A publisher submits a package zip through a guest route; the 25 MiB API default is too small.
                .layer(DefaultBodyLimit::max(65 * 1024 * 1024)),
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
        .route("/api/p2p/contacts/search", get(p2p_routes::search_contacts))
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
        .route("/api/p2p/blobs/pins/sync", post(crate::p2p_pins::sync_blob_pins))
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
        // Agent mesh
        .merge(crate::agent_mesh::routes())
        // Public package SDK v1
        .nest("/api/sdk/v1", crate::sdk::router(state.clone()))
        .merge(crate::mcp::routes(&state))
        .fallback(fallback_handler)
        .layer(axum::middleware::from_fn(verify_browser_origin))
        .layer(axum::middleware::from_fn(locale_negotiation_middleware))
        .layer(axum::middleware::from_fn(request_id_middleware))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .with_state(state)
}

async fn health_handler() -> impl axum::response::IntoResponse {
    check_health(0).await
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

async fn fallback_handler(req: Request) -> Response {
    if req.uri().path().starts_with("/api/") {
        (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({
                "error": "Not Found",
                "message": format!("Route {} not found", req.uri().path()),
            })),
        )
            .into_response()
    } else {
        (StatusCode::NOT_FOUND, "Not Found").into_response()
    }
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
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": format!("Package '{slug}' not found")
        })),
    )
        .into_response()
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
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": format!("Package '{slug}' not found")
        })),
    )
        .into_response()
}

async fn ai_chat_dispatch_handler(State(state): State<AppState>, req: Request) -> Response {
    if let Some(manager) = &state.plugin_manager
        && manager.get_package("ai-chat").await.is_some()
    {
        return manager.dispatch_http("ai-chat", req).await;
    }
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": "Package 'ai-chat' not found"
        })),
    )
        .into_response()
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
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": "Package 'ai-chat' not found"
        })),
    )
        .into_response()
}

