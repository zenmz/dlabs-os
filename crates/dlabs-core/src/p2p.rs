//! Embedded P2P node initialization and management.

use crate::error::CoreError;
use dlabs_config::Config;
use dlabs_p2p::{P2pConfig, P2pHandle, P2pNode};
use std::net::SocketAddr;

/// Start an embedded P2P node using the given DLabs configuration.
pub async fn start_p2p_node(config: &Config) -> Result<P2pHandle, CoreError> {
    let p2p_dir = config.data_dir.join("p2p");
    std::fs::create_dir_all(&p2p_dir)?;

    let identity = p2p_dir.join("identity.key");
    let p2p_config_file = p2p_dir.join("config.json");
    if !p2p_config_file.exists() {
        std::fs::write(&p2p_config_file, b"{}")?;
    }

    let addr = SocketAddr::from(([127, 0, 0, 1], config.ports.p2p));
    let p2p_config = P2pConfig {
        addr,
        identity,
        allow_origin: format!(
            "http://server.test:{port},http://localhost:{port},http://127.0.0.1:{port}",
            port = config.ports.core
        ),
        p2p_port: 0,
        config: p2p_config_file,
        mailbox_router: None,
        mailbox_listener: None,
    };

    P2pNode::start(p2p_config)
        .await
        .map_err(|e| CoreError::P2p(e.to_string()))
}
