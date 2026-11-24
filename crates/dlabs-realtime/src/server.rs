//! Server assembly and lifecycle management.

use crate::broadcaster::Broadcaster;
use crate::config::RealtimeConfig;
use crate::error::RealtimeError;
use crate::http;
use crate::state::RealtimeState;
use crate::ws;
use axum::routing::{get, post};
use axum::Router;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Debug)]
pub struct RealtimeServer {
    pub listener: TcpListener,
    pub state: RealtimeState,
    pub local_addr: SocketAddr,
}

impl RealtimeServer {
    /// Binds the realtime server to the configured host and port.
    pub async fn bind(config: RealtimeConfig) -> Result<Self, RealtimeError> {
        let addr = format!("{}:{}", config.host, config.port);
        let listener = TcpListener::bind(&addr).await?;
        let local_addr = listener.local_addr()?;
        let state = RealtimeState::new(config);

        Ok(Self {
            listener,
            state,
            local_addr,
        })
    }

    /// Obtains an in-process broadcaster handle.
    #[must_use]
    pub fn broadcaster(&self) -> Broadcaster {
        Broadcaster::new(self.state.clone())
    }

    /// Builds the Axum router for the realtime server.
    pub fn router(state: RealtimeState) -> Router {
        Router::new()
            // WebSocket endpoint
            .route("/app/{app_key}", get(ws::ws_upgrade_handler))
            // Reverb / Pusher HTTP API
            .route("/apps/{app_id}/events", post(http::publish_events_handler))
            .route("/apps/{app_id}/batch_events", post(http::batch_events_handler))
            .route("/apps/{app_id}/channels", get(http::list_channels_handler))
            .route("/apps/{app_id}/channels/{channel}", get(http::channel_info_handler))
            // Broadcasting Auth
            .route("/broadcasting/auth", post(http::broadcasting_auth_handler))
            // Health
            .route("/up", get(http::health_check_handler))
            .with_state(state)
    }

    /// Spawns the server on the tokio runtime.
    pub fn spawn(self) -> (JoinHandle<()>, Broadcaster, SocketAddr) {
        let local_addr = self.local_addr;
        let broadcaster = self.broadcaster();
        let app = Self::router(self.state);
        let listener = self.listener;

        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        (handle, broadcaster, local_addr)
    }
}
