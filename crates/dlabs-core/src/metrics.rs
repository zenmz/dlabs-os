//! Embedded host metrics daemon service initialization and management.

use crate::error::CoreError;
use dlabs_config::Config;
use dlabs_metrics::{MetricsConfig, MetricsHandle, MetricsServer};
use std::net::SocketAddr;
use std::time::Duration;

/// Starts an embedded metrics daemon service using the given DLabs configuration.
pub async fn start_metrics_service(config: &Config) -> Result<MetricsHandle, CoreError> {
    let metrics_dir = config.data_dir.join("daemons").join("metrics");
    std::fs::create_dir_all(&metrics_dir)?;

    let db_path = metrics_dir.join("metrics.sqlite");
    let addr = SocketAddr::from(([127, 0, 0, 1], config.ports.metrics));

    #[cfg(target_os = "windows")]
    let default_mount = std::path::PathBuf::from("C:\\");
    #[cfg(not(target_os = "windows"))]
    let default_mount = std::path::PathBuf::from("/");

    let metrics_config = MetricsConfig {
        addr,
        interval: Duration::from_secs(1),
        idle_interval: Duration::from_secs(60),
        history_size: 120,
        mountpoint: default_mount,
        db_path,
        persist_interval: Duration::from_secs(15),
        retention: Duration::from_secs(168 * 3600),
        allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758".to_string(),
    };

    MetricsServer::start(metrics_config)
        .await
        .map_err(|e| CoreError::Metrics(format!("Failed to start metrics service: {e}")))
}
