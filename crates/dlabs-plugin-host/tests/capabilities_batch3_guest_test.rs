#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

use axum::body::to_bytes;
use dlabs_crypt::{Encrypter, Key};
use dlabs_events::EventBus;
use dlabs_plugin_host::cache::CompileCache;
use dlabs_plugin_host::engine::HostEngine;
use dlabs_plugin_host::manager::PluginHostManager;
use dlabs_plugin_host::permissions::PackagePermissions;
use dlabs_plugin_host::state::PluginHostServices;
use dlabs_realtime::{Broadcaster, RealtimeConfig, RealtimeState};

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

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
        p2p: None,
        licensing_tier: "pro".to_string(),
        core_store: Arc::new(RwLock::new(
            dlabs_plugin_host::capabilities::core::CoreStore::default(),
        )),
        package_caller: Arc::new(RwLock::new(None)),
    });

    Arc::new(PluginHostManager::with_services(engine, cache, services))
}

#[tokio::test]
async fn test_guest_capabilities_batch3_all_granted_and_cross_package_call() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());
    manager.register_dispatcher().await;

    // Seed core store with demo project and task
    {
        let mut store = manager.services().core_store.write().await;
        store.add_project("core-proj-1", "DLabs Desktop", "/path/to/desktop");
        store.add_task(
            "task-1",
            "Port DContainer",
            "in_progress",
            Some("core-proj-1".to_string()),
        );
    }

    // Load package A
    let perms_a = PackagePermissions::allow_all();
    manager
        .load_package_with_options(
            "test-pkg-a",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms_a),
            None,
        )
        .await
        .unwrap();

    // Load package B (target for cross-package extension calls)
    let perms_b = PackagePermissions::allow_all();
    manager
        .load_package_with_options(
            "test-pkg-b",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms_b),
            None,
        )
        .await
        .unwrap();

    // 1. P2P: retrieve node identity
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/p2p?action=identity")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["identity"], "mock-p2p-node-identity");

    // 2. Licensing: get package license status
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/licensing")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["valid"], true);
    assert_eq!(json["tier"], "pro");

    // 3. Core: get projects count
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/core")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["count"], 1);

    // 4. Core: update workspace task
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/core?action=update_task")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    // Verify task updated in host core store
    {
        let store = manager.services().core_store.read().await;
        assert_eq!(store.get_task("task-1").unwrap().status, "completed");
    }

    // 5. Cross-package extension call: test-pkg-a calls test-pkg-b
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/packages")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["result"]["point"], "my_extension");
    assert_eq!(json["result"]["method"], "echo");
    assert_eq!(json["result"]["echo"]["ping"], "pong");
}

#[tokio::test]
async fn test_guest_capabilities_batch3_permission_denied() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());
    manager.register_dispatcher().await;

    let mut perms = PackagePermissions::default();
    perms.p2p = false;
    perms.licensing = false;
    perms.core = false;
    perms.packages = HashSet::new(); // no target packages allowed

    manager
        .load_package_with_options(
            "test-pkg-denied",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. P2P denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/p2p?action=identity")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: p2p");

    // 2. Licensing query for other package denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/licensing?pkg=other")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: licensing:other-pkg");

    // 3. Core update task denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/core?action=update_task")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: core");

    // 4. Packages call denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/packages?target=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: packages:disallowed-pkg");
}
