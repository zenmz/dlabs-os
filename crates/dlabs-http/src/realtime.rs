//! In-process Pusher-protocol realtime server (former Laravel Reverb).

use dlabs_config::Config;
use dlabs_realtime::{Broadcaster, RealtimeConfig, RealtimeServer};
use std::sync::Arc;
use tokio::task::JoinHandle;

/// Running realtime server; the broadcaster shares its subscriber state.
#[derive(Debug)]
pub struct RealtimeHandle {
    pub broadcaster: Arc<Broadcaster>,
    task: JoinHandle<()>,
}

impl RealtimeHandle {
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Binds `127.0.0.1:{ports.realtime}` with the node's generated `[realtime]` keys.
pub async fn start_realtime_service(config: &Config) -> Result<RealtimeHandle, String> {
    if !config.realtime.is_complete() {
        return Err("realtime keys are missing from config.toml".to_string());
    }
    let server = RealtimeServer::bind(RealtimeConfig {
        app_id: config.realtime.app_id.clone(),
        app_key: config.realtime.app_key.clone(),
        app_secret: config.realtime.app_secret.clone(),
        host: "127.0.0.1".to_string(),
        port: config.ports.realtime,
        ..RealtimeConfig::default()
    })
    .await
    .map_err(|e| e.to_string())?;
    let (task, broadcaster, _) = server.spawn();
    Ok(RealtimeHandle {
        broadcaster: Arc::new(broadcaster),
        task,
    })
}
