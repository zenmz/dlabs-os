#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_supervisor::{start_supervisor_server, SupervisorConfig};
use serde_json::json;
use std::net::SocketAddr;
use tempfile::tempdir;

#[cfg(unix)]
#[tokio::test]
async fn taken_runner_port_fails_before_any_unit_starts() {
    let tmp = tempdir().expect("tempdir");
    let root = tmp.path().to_path_buf();
    let marker = root.join("started");
    let widget_dir = root.join("widgets").join("Marker");
    std::fs::create_dir_all(&widget_dir).expect("create widget dir");
    let manifest = json!({
        "slug": "marker",
        "daemon": {
            "name": "marker",
            "cwd": "{ROOT}",
            "program": ["/bin/sh", "-c", format!("touch '{}'", marker.display())]
        }
    });
    std::fs::write(widget_dir.join("manifest.json"), manifest.to_string()).expect("write manifest");

    let occupied = std::net::TcpListener::bind("127.0.0.1:0").expect("occupy port");
    let cfg = SupervisorConfig {
        addr: occupied.local_addr().expect("addr"),
        root: root.clone(),
        package_roots: Vec::new(),
        log_dir: root.join("logs"),
        token: "test_runner_secret_token_abcdef123456".to_string(),
        allow_origin: "http://127.0.0.1:5758".to_string(),
        in_process: Vec::new(),
    };

    assert!(start_supervisor_server(cfg).await.is_err());
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!marker.exists(), "a unit was spawned although the runner port was taken");
}

#[cfg(unix)]
#[tokio::test]
async fn in_process_units_are_never_spawned() {
    let tmp = tempdir().expect("tempdir");
    let root = tmp.path().to_path_buf();
    let marker = root.join("started");
    let core_dir = root.join("daemons").join("p2p");
    std::fs::create_dir_all(&core_dir).expect("create daemon dir");
    let manifest = json!({
        "slug": "p2p",
        "kind": "core",
        "daemon": {
            "name": "p2p",
            "cwd": "{ROOT}",
            "program": ["/bin/sh", "-c", format!("touch '{}'", marker.display())]
        }
    });
    std::fs::write(core_dir.join("manifest.json"), manifest.to_string()).expect("write manifest");

    let cfg = SupervisorConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        root: root.clone(),
        package_roots: Vec::new(),
        log_dir: root.join("logs"),
        token: "test_runner_secret_token_abcdef123456".to_string(),
        allow_origin: "http://127.0.0.1:5758".to_string(),
        in_process: vec!["p2p".to_string()],
    };

    let handle = start_supervisor_server(cfg).await.expect("start supervisor");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!marker.exists(), "in-process unit was spawned as a daemon");
    assert!(handle.manager().summary("p2p").await.is_none());
    handle.shutdown().await;
}

#[tokio::test]
async fn test_supervisor_manifest_discovery_and_runner_api() {
    let tmp = tempdir().expect("tempdir");
    let root = tmp.path().to_path_buf();
    let log_dir = root.join("storage").join("logs").join("drunner");
    let token = "test_runner_secret_token_abcdef123456".to_string();

    // 1. Create a widget manifest
    let widget_dir = root.join("widgets").join("TestWidget");
    std::fs::create_dir_all(&widget_dir).expect("create widget dir");
    let widget_manifest = json!({
        "slug": "test-widget",
        "daemon": {
            "name": "test-daemon",
            "runtime": "rust",
            "program": ["echo", "running_widget_daemon"],
            "port": 3099,
            "health": "http://127.0.0.1:{PORT}/healthz",
            "restart": "never"
        }
    });
    std::fs::write(
        widget_dir.join("manifest.json"),
        serde_json::to_string_pretty(&widget_manifest).unwrap(),
    )
    .expect("write widget manifest");

    // 2. Create a units.d dropin with oneshot schedule
    let units_d = root.join("daemons").join("drunner").join("units.d");
    std::fs::create_dir_all(&units_d).expect("create units.d");
    let dropin_manifest = json!({
        "slug": "oneshot-job",
        "daemon": {
            "type": "oneshot",
            "program": ["echo", "scheduled_job_executed"],
            "schedule": {
                "every": "1s",
                "overlap": "skip"
            }
        }
    });
    std::fs::write(
        units_d.join("oneshot-job.json"),
        serde_json::to_string_pretty(&dropin_manifest).unwrap(),
    )
    .expect("write dropin manifest");

    let cfg = SupervisorConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        root: root.clone(),
        package_roots: Vec::new(),
        log_dir,
        token: token.clone(),
        allow_origin: "http://localhost:5758,http://127.0.0.1:5758".to_string(),
        in_process: Vec::new(),
    };

    let handle = start_supervisor_server(cfg).await.expect("start supervisor");
    let addr = handle.addr();
    let client = reqwest::Client::new();

    // 1. GET /healthz (unauthenticated)
    let res = client
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .expect("get healthz");
    assert_eq!(res.status(), 200);
    let healthz_body: serde_json::Value = res.json().await.expect("json");
    assert_eq!(healthz_body["status"], "ok");
    assert_eq!(healthz_body["unit"], 2);

    // 2. Auth rejection: missing token
    let unauth_res = client
        .get(format!("http://{addr}/units"))
        .send()
        .await
        .expect("send unauth");
    assert_eq!(unauth_res.status(), 401);

    // 3. Origin rejection: disallowed origin
    let forbidden_res = client
        .get(format!("http://{addr}/units?token={token}"))
        .header("Origin", "http://evil.com")
        .send()
        .await
        .expect("send forbidden");
    assert_eq!(forbidden_res.status(), 403);

    // 4. GET /units with valid token & origin
    let units_res = client
        .get(format!("http://{addr}/units?token={token}"))
        .header("Origin", "http://localhost:5758")
        .send()
        .await
        .expect("get units");
    assert_eq!(units_res.status(), 200);
    let units_body: serde_json::Value = units_res.json().await.expect("json");
    let units_arr = units_body["unit"].as_array().expect("unit array");
    assert_eq!(units_arr.len(), 2);

    let slugs: Vec<&str> = units_arr.iter().map(|u| u["slug"].as_str().unwrap()).collect();
    assert!(slugs.contains(&"test-widget"));
    assert!(slugs.contains(&"oneshot-job"));

    // 5. GET /units/test-widget
    let one_res = client
        .get(format!("http://{addr}/units/test-widget?token={token}"))
        .send()
        .await
        .expect("get one unit");
    assert_eq!(one_res.status(), 200);
    let one_body: serde_json::Value = one_res.json().await.expect("json");
    assert_eq!(one_body["slug"], "test-widget");

    // 6. POST /units/test-widget/stop
    let stop_res = client
        .post(format!("http://{addr}/units/test-widget/stop?token={token}"))
        .send()
        .await
        .expect("stop unit");
    assert_eq!(stop_res.status(), 200);
    let stop_body: serde_json::Value = stop_res.json().await.expect("json");
    assert_eq!(stop_body["status"], "stopped");

    // 7. POST /units/oneshot-job/run
    let run_res = client
        .post(format!("http://{addr}/units/oneshot-job/run?token={token}"))
        .send()
        .await
        .expect("run oneshot");
    assert_eq!(run_res.status(), 200);

    // 8. GET /units/oneshot-job/riwayat
    let history_res = client
        .get(format!("http://{addr}/units/oneshot-job/riwayat?token={token}"))
        .send()
        .await
        .expect("get history");
    assert_eq!(history_res.status(), 200);
    let hist_body: serde_json::Value = history_res.json().await.expect("json");
    assert!(hist_body["riwayat"].as_array().is_some());

    // 9. POST /reload
    let reload_res = client
        .post(format!("http://{addr}/reload?token={token}"))
        .send()
        .await
        .expect("reload");
    assert_eq!(reload_res.status(), 200);

    handle.shutdown().await;
}
