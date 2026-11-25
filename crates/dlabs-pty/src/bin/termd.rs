use dlabs_pty::{start_pty_server, PtyConfig};
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config = PtyConfig::parse_cli();
    info!(
        addr = %config.addr,
        shell = %config.shell,
        tmux = %config.tmux,
        "starting termd"
    );

    let handle = start_pty_server(config).await?;
    info!(addr = %handle.addr(), "termd listening");

    tokio::signal::ctrl_c().await?;
    info!("shutting down termd");
    handle.shutdown().await;

    Ok(())
}
