#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

use axum::body::to_bytes;
use dlabs_crypt::{Encrypter, Key};
use dlabs_plugin_host::cache::CompileCache;
use dlabs_plugin_host::engine::HostEngine;
use dlabs_plugin_host::manager::PluginHostManager;
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};
use dlabs_plugin_host::state::PluginHostServices;

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

fn create_test_manager(temp_dir: &std::path::Path) -> Arc<PluginHostManager> {
    let engine = Arc::new(HostEngine::new().expect("Failed to create engine"));
    let cache = Arc::new(CompileCache::new(temp_dir.join("cache")));

    let mut settings_map = HashMap::new();
    settings_map.insert("node_id".to_string(), "node-test-123".to_string());

    let key = Key::from_bytes([0x55; 32]);
    let encrypter = Arc::new(Encrypter::new(key, Vec::new()));

    let services = Arc::new(PluginHostServices {
        settings: Arc::new(RwLock::new(settings_map)),
        encrypter: Some(encrypter),
        i18n: Arc::new(dlabs_i18n::I18n::default()),
        base_packages_dir: temp_dir.join("packages"),
        projects_dir: Some(temp_dir.join("projects")),
        home_dir: Some(temp_dir.join("home")),
        ..Default::default()
    });

    Arc::new(PluginHostManager::with_services(engine, cache, services))
}

#[tokio::test]
async fn test_guest_capabilities_all_granted() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());

    let mut perms = PackagePermissions::allow_all();
    perms.files.push(FileScopePermission {
        scope: "projects".to_string(),
        access: FileAccess::ReadWrite,
    });

    manager
        .load_package_with_options(
            "test-granted",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. Guest DB capability
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/db")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["count"], 1);

    // 2. Guest KV capability
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/kv")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["value"], "guest_value");

    // 3. Guest Settings capability
    let req = axum::extract::Request::builder()
        .method("GET")
        .uri("/test-granted/cap/settings")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["value"], "node-test-123");

    // 4. Guest Log capability
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/log")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    // 5. Guest i18n capability
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/i18n")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    // 6. Guest Files capability (data scope)
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/files")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["content"], "guest component file");

    // 7. Guest Secrets capability
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-granted/cap/secrets")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-granted", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["decrypted"], "guest secret message");
}

#[tokio::test]
async fn test_guest_capabilities_permission_denied() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());

    // Explicitly deny db, kv, files:projects, secrets, and settings
    let perms = PackagePermissions {
        db: false,
        kv: false,
        settings: HashSet::new(),
        log: true,
        i18n: true,
        files: Vec::new(),
        secrets: HashSet::new(),
        ..Default::default()
    };

    manager
        .load_package_with_options(
            "test-denied",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. DB permission denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-denied/cap/db")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: db");

    // 2. KV permission denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-denied/cap/kv")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: kv");

    // 3. Files projects scope denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-denied/cap/files?scope=projects")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: files:projects");

    // 4. Secrets permission denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-denied/cap/secrets")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: secrets:encrypt");

    // 5. Settings permission denied
    let req = axum::extract::Request::builder()
        .method("GET")
        .uri("/test-denied/cap/settings?key=secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "not_found_or_denied");
    assert!(json["value"].is_null());
}
