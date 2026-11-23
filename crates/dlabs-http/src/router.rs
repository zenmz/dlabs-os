//! Application routing and strangler dispatch.

use crate::health::check_health;
use crate::locale::{ResolvedLocale, locale_negotiation_middleware};
use crate::origin::verify_browser_origin;
use crate::request_id::request_id_middleware;
use crate::shell::{render_shell_html, resolve_boot_payload};
use crate::static_files::serve_static_file;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use dlabs_db::DbPool;
use dlabs_i18n::I18n;
use dlabs_legacy::{LegacyForwarder, ModuleState, OwnershipMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

/// Shared application state for DLabsOS HTTP server.
#[derive(Clone)]
pub struct AppState {
    pub forwarder: Arc<LegacyForwarder>,
    pub ownership: Arc<OwnershipMap>,
    pub legacy_port: u16,
    pub force_legacy: Vec<String>,
    pub db_pool: Option<DbPool>,
    pub i18n: Arc<I18n>,
    pub workspace_root: PathBuf,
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
            db_pool: None,
            i18n: Arc::new(I18n::default()),
            workspace_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        }
    }

    /// Sets the database pool for native queries.
    #[must_use]
    pub fn with_db_pool(mut self, pool: DbPool) -> Self {
        self.db_pool = Some(pool);
        self
    }

    /// Sets the workspace root directory for static files and templates.
    #[must_use]
    pub fn with_workspace_root(mut self, root: PathBuf) -> Self {
        self.workspace_root = root;
        self
    }
}

/// Constructs the Axum application router with health check, origin guard, request tracking, and strangler reverse proxy.
pub fn create_app(state: AppState) -> Router {
    Router::new()
        .route("/_core/up", get(health_handler))
        .route("/", get(shell_handler))
        .route("/build/{*path}", get(build_handler))
        .route("/storage/{*path}", get(storage_handler))
        .route("/favicon.ico", get(favicon_handler))
        .route("/robots.txt", get(robots_handler))
        .fallback(fallback_handler)
        .layer(axum::middleware::from_fn(verify_browser_origin))
        .layer(axum::middleware::from_fn(locale_negotiation_middleware))
        .layer(axum::middleware::from_fn(request_id_middleware))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .with_state(state)
}

async fn health_handler(State(state): State<AppState>) -> impl axum::response::IntoResponse {
    check_health(state.legacy_port).await
}

async fn shell_handler(State(state): State<AppState>, req: Request) -> Response {
    let resolution = state.ownership.resolve("GET", "/", &state.force_legacy);
    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    let locale = req
        .extensions()
        .get::<ResolvedLocale>()
        .map(|l| l.0.as_str())
        .unwrap_or("en");

    let boot = resolve_boot_payload(state.db_pool.as_ref(), locale).await;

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
    req: Request,
) -> Response {
    let request_path = format!("/build/{path}");
    let resolution = state.ownership.resolve("GET", &request_path, &state.force_legacy);
    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    let build_dir = state.workspace_root.join("public/build");
    let is_immutable = path.starts_with("assets/");
    serve_static_file(&build_dir, &path, is_immutable).await
}

async fn storage_handler(
    State(state): State<AppState>,
    axum::extract::Path(path): axum::extract::Path<String>,
    req: Request,
) -> Response {
    let request_path = format!("/storage/{path}");
    let resolution = state.ownership.resolve("GET", &request_path, &state.force_legacy);
    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    let storage_dir = state.workspace_root.join("storage/app/public");
    serve_static_file(&storage_dir, &path, false).await
}

async fn favicon_handler(State(state): State<AppState>, req: Request) -> Response {
    let resolution = state.ownership.resolve("GET", "/favicon.ico", &state.force_legacy);
    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    let public_dir = state.workspace_root.join("public");
    serve_static_file(&public_dir, "favicon.ico", false).await
}

async fn robots_handler(State(state): State<AppState>, req: Request) -> Response {
    let resolution = state.ownership.resolve("GET", "/robots.txt", &state.force_legacy);
    if resolution.state != ModuleState::Rust {
        let client_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        return state.forwarder.forward(req, client_ip).await;
    }

    let public_dir = state.workspace_root.join("public");
    serve_static_file(&public_dir, "robots.txt", false).await
}

async fn fallback_handler(State(state): State<AppState>, req: Request) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();

    let resolution = state.ownership.resolve(&method, &path, &state.force_legacy);
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip());

    match resolution.state {
        ModuleState::Legacy | ModuleState::Shadow => state.forwarder.forward(req, client_ip).await,
        ModuleState::Rust => {
            tracing::debug!(
                module = ?resolution.module_name,
                "Route {} {} owned by Rust; forwarding to legacy fallback",
                method,
                path
            );
            state.forwarder.forward(req, client_ip).await
        }
    }
}
