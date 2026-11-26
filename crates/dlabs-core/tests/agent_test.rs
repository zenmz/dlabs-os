#![allow(clippy::unwrap_used, clippy::expect_used, clippy::field_reassign_with_default)]

use dlabs_agent::driver::mock::MockDriver;
use dlabs_agent::manager::AgentManager;
use dlabs_config::{Config, PortLayout, Profile};
use dlabs_core::{create_agent_manager, start_agent_service};
use std::sync::Arc;
use tempfile::tempdir;

#[tokio::test]
async fn test_core_agent_service_lifecycle() {
    let tmp = tempdir().unwrap();

    let mut config = Config {
        profile: Profile::Dev,
        data_dir: tmp.path().to_path_buf(),
        workspace_root: Default::default(),
        install_root: None,
        legacy_path: None,
        log_level: "info".to_string(),
        port_offset: 0,
        ports: PortLayout::for_profile(Profile::Dev),
        secrets: Default::default(),
        realtime: Default::default(),
        legacy: Default::default(),
    };

    // Use ephemeral port for ai_chat
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    config.ports.ai_chat = port;

    // Test creating default manager
    let default_manager = create_agent_manager(&config);
    assert_eq!(default_manager.active_count().await, 0);

    // Create manager with mock driver for predictable testing
    let mock_driver = Arc::new(MockDriver::with_response("Core Agent Ready"));
    let manager = Arc::new(AgentManager::new(mock_driver));

    let handle = start_agent_service(&config, Some(manager)).await.unwrap();
    assert_eq!(handle.addr.port(), port);

    let client = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{port}");

    // Test /healthz
    let health: serde_json::Value = client
        .get(format!("{url}/healthz"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");

    // Test sending chat message
    let resp: serde_json::Value = client
        .post(format!("{url}/v1/sessions/core-test-session/messages"))
        .json(&serde_json::json!({
            "text": "Hello Core Agent",
            "started": false
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(resp["reply"], "Core Agent Ready");

    handle.shutdown();
}
