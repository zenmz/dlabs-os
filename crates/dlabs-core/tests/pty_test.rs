#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_config::{Config, PortLayout, Profile};
use dlabs_core::start_pty_service;
use tempfile::tempdir;

#[tokio::test]
async fn test_embedded_pty_service_startup() {
    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().to_path_buf();

    let mut ports = PortLayout::for_profile(Profile::Dev);
    ports.pty = 0; // OS assigns random ephemeral port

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

    let handle = start_pty_service(&config).await.expect("start pty service");
    let addr = handle.addr();

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .expect("get healthz");

    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.expect("body"), "ok");

    handle.shutdown().await;
}
