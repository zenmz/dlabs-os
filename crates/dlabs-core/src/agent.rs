//! In-process agent runtime service initialization for DLabsOS.

use crate::error::CoreError;
use dlabs_agent::{start_agent_server, AgentHandle, AgentManager, AgentServerConfig};
use dlabs_config::Config;
use std::net::SocketAddr;
use std::sync::Arc;

/// Creates an AgentManager instance configured for the system.
pub fn create_agent_manager(config: &Config) -> Arc<AgentManager> {
    Arc::new(AgentManager::for_config(config))
}

/// Starts the in-process agent runtime service using the platform configuration.
pub async fn start_agent_service(
    config: &Config,
    manager: Option<Arc<AgentManager>>,
) -> Result<AgentHandle, CoreError> {
    let mgr = manager.unwrap_or_else(|| create_agent_manager(config));
    let addr = SocketAddr::from(([127, 0, 0, 1], config.ports.ai_chat));
    let allow_origin = format!(
        "http://server.test:{},http://localhost:{},http://127.0.0.1:{}",
        config.ports.core, config.ports.core, config.ports.core
    );

    let server_config = AgentServerConfig { addr, allow_origin };

    start_agent_server(server_config, mgr)
        .await
        .map_err(CoreError::Agent)
}
