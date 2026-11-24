use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::any;
use std::sync::Arc;

use crate::manager::PluginHostManager;

/// Construct Axum router dispatching requests under `/{slug}` and `/{slug}/*path` to the plugin host manager.
pub fn plugin_router(manager: Arc<PluginHostManager>) -> Router {
    Router::new()
        .route("/{slug}", any(handle_plugin_root))
        .route("/{slug}/{*path}", any(handle_plugin_path))
        .with_state(manager)
}

async fn handle_plugin_root(
    State(manager): State<Arc<PluginHostManager>>,
    Path(slug): Path<String>,
    req: Request,
) -> Response {
    manager.dispatch_http(&slug, req).await
}

async fn handle_plugin_path(
    State(manager): State<Arc<PluginHostManager>>,
    Path((slug, _path)): Path<(String, String)>,
    req: Request,
) -> Response {
    manager.dispatch_http(&slug, req).await
}
