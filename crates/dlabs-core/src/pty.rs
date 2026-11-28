//! Embedded PTY terminal service initialization for DLabsOS.

use crate::error::CoreError;
use dlabs_config::Config;
use dlabs_pty::{load_or_create_token, start_pty_server, PtyConfig, PtyHandle};
use std::net::SocketAddr;

/// Starts the embedded PTY terminal service using the unified platform configuration.
pub async fn start_pty_service(config: &Config) -> Result<PtyHandle, CoreError> {
    let mut pty_cfg = PtyConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], config.ports.pty)),
        // The workspace talks to this socket straight from the browser, so the core origin must be allowed
        // (the default list carries only the production port).
        allow_origin: format!(
            "http://127.0.0.1:{core},http://localhost:{core},http://server.test:{core}",
            core = config.ports.core
        ),
        ..Default::default()
    };

    let token_dir = config.data_dir.join("daemons").join("dcode");
    let token_path = token_dir.join("token");
    if let Ok(tok) = load_or_create_token(Some(&token_path)) {
        pty_cfg.token = tok;
        pty_cfg.token_file = Some(token_path);
    }

    start_pty_server(pty_cfg)
        .await
        .map_err(|e| CoreError::Pty(e.to_string()))
}
