#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_config::{Config, PortLayout, Profile};
use dlabs_core::start_metrics_service;
use tempfile::tempdir;

#[tokio::test]
async fn test_core_starts_embedded_metrics_service() {
    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().to_path_buf();

    let mut ports = PortLayout::for_profile(Profile::Dev);
    ports.metrics = 0; // OS assigns random ephemeral port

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

    let handle = start_metrics_service(&config).await.expect("start metrics");
    let local_addr = handle.local_addr();

    let client = reqwest::Client::new();
    let res = client
        .get(format!("http://{local_addr}/healthz"))
        .send()
        .await
        .expect("get healthz");
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), "ok\n");

    let info_res = client
        .get(format!("http://{local_addr}/info"))
        .send()
        .await
        .expect("get info");
    assert_eq!(info_res.status(), 200);

    handle.shutdown().await;
}
