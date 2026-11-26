//! Embedded host metrics daemon service initialization and management.

use crate::error::CoreError;
use dlabs_config::Config;
use dlabs_metrics::{MetricsConfig, MetricsHandle, MetricsServer};
use std::net::SocketAddr;

/// Starts an embedded metrics daemon service using the given DLabs configuration.
pub async fn start_metrics_service(config: &Config) -> Result<MetricsHandle, CoreError> {
    let metrics_dir = config.data_dir.join("daemons").join("metrics");
    std::fs::create_dir_all(&metrics_dir)?;

    let metrics_config = MetricsConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], config.ports.metrics)),
        db_path: metrics_dir.join("metrics.sqlite"),
        allow_origin: format!(
            "http://server.test:{port},http://localhost:{port},http://127.0.0.1:{port}",
            port = config.ports.core
        ),
        ..MetricsConfig::default()
    };

    MetricsServer::start(metrics_config)
        .await
        .map_err(|e| CoreError::Metrics(format!("Failed to start metrics service: {e}")))
}
