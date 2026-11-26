//! In-process full supervisor service initialization for DLabsOS.

use crate::error::CoreError;
use dlabs_config::Config;
use dlabs_supervisor::{
    load_or_create_runner_token, start_supervisor_server, SupervisorConfig, SupervisorHandle,
};
use std::net::SocketAddr;

/// Starts the in-process supervisor service using the platform configuration.
pub async fn start_supervisor_service(config: &Config) -> Result<SupervisorHandle, CoreError> {
    let root = config.workspace_root.clone();
    let log_dir = config.data_dir.join("logs").join("drunner");
    let token_dir = config.data_dir.join("daemons").join("drunner");
    let token_path = token_dir.join("token");

    let token = load_or_create_runner_token(Some(&token_path))
        .map_err(|e| CoreError::Supervisor(dlabs_supervisor::SupervisorError::Io(e)))?;

    let allow_origin = format!(
        "http://server.test:{},http://localhost:{},http://127.0.0.1:{}",
        config.ports.core, config.ports.core, config.ports.core
    );

    let supervisor_config = SupervisorConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], config.ports.runner)),
        root,
        package_roots: config.package_roots().to_vec(),
        log_dir,
        token,
        allow_origin,
        // The embedded node replaces the legacy `p2pd` daemon manifest.
        in_process: vec!["p2p".to_string()],
    };

    start_supervisor_server(supervisor_config)
        .await
        .map_err(|e| CoreError::Supervisor(dlabs_supervisor::SupervisorError::General(e.to_string())))
}
