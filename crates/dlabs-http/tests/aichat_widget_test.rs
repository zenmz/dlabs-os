#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_legacy::LegacyForwarder;
use dlabs_legacy::ownership::OwnershipMap;
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const AICHAT_WASM: &[u8] = include_bytes!("../../../widgets/AiChat/server/backend.wasm");

async fn setup_aichat_app() -> (axum::Router, tempfile::TempDir, sqlx::SqlitePool) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Ensure storage and data directories exist
    std::fs::create_dir_all(workspace_root.join("storage").join("ai-chat")).expect("create storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("ai-chat")).expect("create package dir");

    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));
    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: workspace_root.join("packages"),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));

    // Define AiChat permissions
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.http.insert("127.0.0.1".to_string());
    perms.http.insert("localhost".to_string());
    perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.files.push(FileScopePermission {
        scope: "storage".to_string(),
        access: FileAccess::ReadWrite,
    });

    // Load AiChat package component
    manager
        .load_package_with_options(
            "ai-chat",
            "1.0.0",
            AICHAT_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load ai-chat package");

    // Run baseline migration into package database
    let baseline_sql = include_str!("../../../widgets/AiChat/server/migrations/0001_baseline.sql");
    let package_opt = manager.get_package("ai-chat").await;
    let pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("ai-chat db pool");

    sqlx::raw_sql(baseline_sql)
        .execute(&pool)
        .await
        .expect("run ai-chat baseline migration");

    let ownership_content =
        std::fs::read_to_string("crates/dlabs-legacy/ownership.toml").unwrap_or_else(|_| {
            std::fs::read_to_string("../../crates/dlabs-legacy/ownership.toml").unwrap_or_default()
        });
    let ownership = Arc::new(OwnershipMap::from_toml_str(&ownership_content).unwrap_or_default());
    let forwarder = Arc::new(LegacyForwarder::new(8000));

    let state = dlabs_http::router::AppState::new(forwarder, ownership, 8000, Vec::new())
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager);

    let app = dlabs_http::router::create_app(state);
    (app, temp_dir, pool)
}

#[tokio::test]
async fn test_models_and_commands() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // 1. GET /api/ai-chat/models
    let req = Request::builder()
        .uri("/api/ai-chat/models")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["models"].as_array().unwrap().len() >= 3);
    assert_eq!(val["default_model"], "claude-3-5-sonnet-20241022");
    assert_eq!(val["efforts"], json!(["low", "medium", "high"]));

    // 2. GET /api/ai-chat/commands
    let req = Request::builder()
        .uri("/api/ai-chat/commands")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let cmds = val["commands"].as_array().unwrap();
    assert!(cmds.iter().any(|c| c["id"] == "context"));
    assert!(cmds.iter().any(|c| c["id"] == "cost"));
}

#[tokio::test]
async fn test_memory_and_persona_read_write() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // 1. Initial memory empty
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "");

    // 2. Update memory
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "content": "Important user notes and preferences." }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Important user notes and preferences.");

    // 3. Verify memory GET
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Important user notes and preferences.");

    // 4. Initial persona empty
    let req = Request::builder()
        .uri("/api/ai-chat/persona")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "");

    // 5. Update persona
    let req = Request::builder()
        .uri("/api/ai-chat/persona")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "content": "Assistant acts as a Senior Systems Architect." }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Assistant acts as a Senior Systems Architect.");
}

#[tokio::test]
async fn test_settings_and_guard_config() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // 1. Initial settings
    let req = Request::builder()
        .uri("/api/ai-chat/settings")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["enabled"], true);
    assert_eq!(val["rate_per_minute"], 12);
    assert_eq!(val["daily_cost_cap"], 5.0);
    assert_eq!(val["default_provider"], "claude");

    // 2. Update settings
    let req = Request::builder()
        .uri("/api/ai-chat/settings")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "enabled": true,
            "rate_per_minute": 30,
            "daily_cost_cap": 10.0,
            "currency": "usd",
            "usd_to_idr_rate": 16000.0,
            "default_provider": "claude",
            "default_model": "claude-3-5-sonnet-20241022",
            "system_message": "Always answer concisely."
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["rate_per_minute"], 30);
    assert_eq!(val["daily_cost_cap"], 10.0);
    assert_eq!(val["system_message"], "Always answer concisely.");
}

#[tokio::test]
async fn test_agent_confirmations() {
    let (app, _temp, pool) = setup_aichat_app().await;

    // 1. Initial confirmations empty
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["confirmations"].as_array().unwrap().is_empty());

    // 2. Insert pending confirmation
    sqlx::query(
        "INSERT INTO ai_chat_agent_confirmations (
            id, kind, target, peer, capability, project_ref, args, question, thread_id,
            summary, status, corr_id, result, created_at, updated_at
        ) VALUES (
            'conf-test-1', 'action', 'local', NULL, 'dproject.create_file', NULL, '{}',
            'Allow file creation?', 't-1', 'Create main.rs', 'pending', 'c-1', NULL,
            '2026-11-25T00:00:00Z', '2026-11-25T00:00:00Z'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 3. Confirmations list has 1 item
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let list = val["confirmations"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], "conf-test-1");
    assert_eq!(list[0]["status"], "pending");

    // 4. Approve confirmation
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-test-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["confirmation"]["status"], "approved");

    // 5. Duplicate approve -> 409
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-test-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn test_session_scope_binding_and_message_turn() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // 1. Initial state
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/state")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["peer_data"], false);

    // 2. Reject P2P contact session
    let req = Request::builder()
        .uri("/api/ai-chat/p2p-test-session/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "text": "Hello contact!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 3. First scoped message on session-a
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Hello assistant from DProject!",
            "scope": {
                "provider": "dproject",
                "ref": { "project_id": 101 },
                "peer_content": true
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["reply"].as_str().unwrap().contains("Assistant response"));
    assert_eq!(val["peer_data"], true);

    // 4. Repeated send with identical scope -> 200 OK
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Second question from DProject!",
            "scope": {
                "provider": "dproject",
                "ref": { "project_id": 101 }
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 5. Send with different scope -> 422 Unprocessable
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Trying to use DCode scope here!",
            "scope": {
                "provider": "dcode",
                "ref": { "file": "main.rs" }
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Verify session state now has peer_data true
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/state")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["peer_data"], true);

    // 7. Recall query searches past messages
    let req = Request::builder()
        .uri("/api/ai-chat/recall?q=DProject")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(!val["results"].as_array().unwrap().is_empty());
}
