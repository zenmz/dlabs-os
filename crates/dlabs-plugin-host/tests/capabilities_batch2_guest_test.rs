#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use std::collections::HashMap;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

use axum::body::to_bytes;
use dlabs_crypt::{Encrypter, Key};
use dlabs_events::EventBus;
use dlabs_plugin_host::cache::CompileCache;
use dlabs_plugin_host::engine::HostEngine;
use dlabs_plugin_host::manager::PluginHostManager;
use dlabs_plugin_host::permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
use dlabs_plugin_host::state::PluginHostServices;
use dlabs_realtime::{Broadcaster, RealtimeConfig, RealtimeState};

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

async fn spawn_mock_http_server(listener: TcpListener) {
    let app = axum::Router::new().route(
        "/health",
        axum::routing::get(|| async { "{\"status\":\"healthy\"}" }),
    );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
}

fn create_test_manager(temp_dir: &std::path::Path) -> Arc<PluginHostManager> {
    let engine = Arc::new(HostEngine::new().expect("Failed to create engine"));
    let cache = Arc::new(CompileCache::new(temp_dir.join("cache")));

    let key = Key::from_bytes([0x55; 32]);
    let encrypter = Arc::new(Encrypter::new(key, Vec::new()));
    let broadcaster = Arc::new(Broadcaster::new(RealtimeState::new(
        RealtimeConfig::default(),
    )));

    let services = Arc::new(PluginHostServices {
        settings: Arc::new(RwLock::new(HashMap::new())),
        encrypter: Some(encrypter),
        i18n: Arc::new(dlabs_i18n::I18n::default()),
        base_packages_dir: temp_dir.join("packages"),
        projects_dir: Some(temp_dir.join("projects")),
        home_dir: Some(temp_dir.join("home")),
        http_client: reqwest::Client::new(),
        event_bus: Arc::new(EventBus::default()),
        broadcaster: Some(broadcaster),
        job_queue: None,
        ..Default::default()
    });

    Arc::new(PluginHostManager::with_services(engine, cache, services))
}

#[tokio::test]
async fn test_guest_capabilities_batch2_all_granted() {
    let temp_dir = tempfile::tempdir().unwrap();
    let projects_dir = temp_dir.path().join("projects");
    tokio::fs::create_dir_all(&projects_dir).await.unwrap();

    // Initialize git repository in granted projects directory
    let git_init = tokio::process::Command::new("git")
        .arg("init")
        .current_dir(&projects_dir)
        .output()
        .await
        .unwrap();
    assert!(git_init.status.success());

    tokio::fs::write(projects_dir.join("workspace_item.txt"), b"initial content")
        .await
        .unwrap();

    let git_add = tokio::process::Command::new("git")
        .args(["add", "workspace_item.txt"])
        .current_dir(&projects_dir)
        .output()
        .await
        .unwrap();
    assert!(git_add.status.success());
    tokio::fs::write(projects_dir.join("workspace_item.txt"), b"test content")
        .await
        .unwrap();

    // Spawn mock HTTP server on dynamic port
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    spawn_mock_http_server(listener).await;

    let manager = create_test_manager(temp_dir.path());

    let mut perms = PackagePermissions::allow_all();
    perms.files.push(FileScopePermission {
        scope: "projects".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.http.insert(format!("127.0.0.1:{port}"));
    perms.process = vec![ProcessPermission {
        program: "git".to_string(),
        args: ProcessArgs::Any,
    }];

    manager
        .load_package_with_options(
            "test-batch2-granted",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. Process: run `git status --porcelain` in granted projects directory
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-granted/cap/process?cwd=projects")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["exit_code"], 0);
    assert!(
        json["stdout"]
            .as_str()
            .unwrap()
            .contains("workspace_item.txt")
    );

    // 2. HTTP Client: outbound request to allowlisted mock server
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri(format!("/test-batch2-granted/cap/http-client?port={port}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["http_status"], 200);

    // 3. Realtime: publish to package-owned channel
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-granted/cap/realtime")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    // 4. Bus: publish system event
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-granted/cap/bus")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    // 5. Bus: enqueue background job
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-granted/cap/bus?action=enqueue")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert!(!json["job_id"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn test_guest_capabilities_batch2_permission_denied() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());

    let mut perms = PackagePermissions::default();
    perms.process = vec![ProcessPermission {
        program: "git".to_string(),
        args: ProcessArgs::List(vec!["log".to_string()]),
    }];
    perms.http.insert("127.0.0.1:3050".to_string());
    perms.bus = false;

    manager
        .load_package_with_options(
            "test-batch2-denied",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. Process disallowed program
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-denied/cap/process?prog=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: process:disallowed_bin");

    // 2. Process disallowed args
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-denied/cap/process?args=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: process:git:args");

    // 3. HTTP Client disallowed destination
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-denied/cap/http-client?host=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["error"],
        "permission-denied: http-client:disallowed.example.com"
    );

    // 4. Realtime disallowed channel
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-denied/cap/realtime?channel=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["error"],
        "permission-denied: realtime:disallowed:channel"
    );

    // 5. Bus permission denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-batch2-denied/cap/bus")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-batch2-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: bus");
}
