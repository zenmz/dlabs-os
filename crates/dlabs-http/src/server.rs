//! HTTP server execution wrapper.

use axum::Router;
use std::net::SocketAddr;
use tokio::net::TcpListener;

/// Serves the Axum router on a TCP listener with client connection info enabled.
pub async fn run_server(listener: TcpListener, app: Router) -> Result<(), std::io::Error> {
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}
