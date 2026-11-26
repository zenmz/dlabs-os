#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_config::{Config, PortLayout, Profile};
use dlabs_core::start_p2p_node;
use tempfile::tempdir;

#[tokio::test]
async fn test_core_starts_embedded_p2p_node() {
    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().to_path_buf();

    // Use ephemeral port 0 by overriding PortLayout
    let mut ports = PortLayout::for_profile(Profile::Dev);
    ports.p2p = 0;

    let config = Config {
        profile: Profile::Dev,
        data_dir,
        workspace_root: Default::default(),
        install_root: None,
        legacy_path: None,
        log_level: "info".to_string(),
        port_offset: 0,
        ports,
        secrets: Default::default(),
        realtime: Default::default(),
        legacy: Default::default(),
    };

    let handle = start_p2p_node(&config).await.expect("start P2P node from core");

    let endpoint_id = handle.endpoint_id().to_string();
    assert_eq!(endpoint_id.len(), 64);

    let local_addr = handle.local_addr();
    assert_ne!(local_addr.port(), 0);

    // Verify HTTP endpoint responds
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{local_addr}/healthz"))
        .send()
        .await
        .expect("healthz request");
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "ok");

    handle.shutdown().await;
}
