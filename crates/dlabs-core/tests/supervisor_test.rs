#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_config::{Config, PortLayout, Profile};
use dlabs_core::start_supervisor_service;
use tempfile::tempdir;

#[tokio::test]
async fn test_core_starts_embedded_supervisor_service() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().to_path_buf();

    let mut ports = PortLayout::for_profile(Profile::Dev);
    ports.runner = 0; // OS assigns random ephemeral port

    let config = Config {
        profile: Profile::Dev,
        data_dir: root.clone(),
        workspace_root: Default::default(),
        install_root: None,
        legacy_path: Some(root),
        log_level: "info".to_string(),
        port_offset: 0,
        ports,
        secrets: Default::default(),
        realtime: Default::default(),
        legacy: Default::default(),
    };

    let handle = start_supervisor_service(&config)
        .await
        .expect("start supervisor");
    let addr = handle.addr();

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .expect("get healthz");

    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json");
    assert_eq!(body["status"], "ok");

    handle.shutdown().await;
}
