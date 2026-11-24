//! Standalone metricsd daemon binary.

use dlabs_metrics::{MetricsConfig, MetricsServer};
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = MetricsConfig::parse_cli();
    info!(
        addr = %config.addr,
        interval = ?config.interval,
        idle = ?config.idle_interval,
        db = %config.db_path.display(),
        mount = %config.mountpoint.display(),
        "starting metricsd daemon..."
    );

    let handle = MetricsServer::start(config).await?;

    tokio::signal::ctrl_c().await?;
    info!("metricsd daemon shutting down gracefully...");
    handle.shutdown().await;

    Ok(())
}
