//! Application routing and strangler dispatch.

use crate::health::check_health;
use crate::locale::locale_negotiation_middleware;
use crate::origin::verify_browser_origin;
use crate::request_id::request_id_middleware;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::response::Response;
use axum::routing::get;
use dlabs_legacy::{LegacyForwarder, ModuleState, OwnershipMap};
use std::net::SocketAddr;
use std::sync::Arc;

/// Shared application state for DLabsOS HTTP server.
#[derive(Clone)]
pub struct AppState {
    pub forwarder: Arc<LegacyForwarder>,
    pub ownership: Arc<OwnershipMap>,
    pub legacy_port: u16,
    pub force_legacy: Vec<String>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("legacy_port", &self.legacy_port)
            .field("force_legacy", &self.force_legacy)
            .finish_non_exhaustive()
    }
}

/// Constructs the Axum application router with health check, origin guard, request tracking, and strangler reverse proxy.
pub fn create_app(state: AppState) -> Router {
    Router::new()
        .route("/_core/up", get(health_handler))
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
                "Route {} {} owned by Rust; forwarding to legacy fallback during P0",
                method,
                path
            );
            state.forwarder.forward(req, client_ip).await
        }
    }
}
