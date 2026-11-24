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

const DVAULT_WASM: &[u8] = include_bytes!("../../../plugins/DVault/server/backend.wasm");

async fn setup_dvault_app() -> (axum::Router, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Ensure storage and data directories exist
    std::fs::create_dir_all(workspace_root.join("storage").join("dlabs-os")).expect("create storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dvault")).expect("create package dir");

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

    // Define DVault permissions
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        p2p: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.files.push(FileScopePermission {
        scope: "storage".to_string(),
        access: FileAccess::ReadWrite,
    });

    // Load DVault package component
    manager
        .load_package_with_options(
            "dvault",
            "1.0.0",
            DVAULT_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dvault package");

    // Run baseline migration into package database
    let baseline_sql = include_str!("../../../plugins/DVault/server/migrations/0001_baseline.sql");
    let package_opt = manager.get_package("dvault").await;
    if let Some(pkg) = package_opt
        && let Some(pool) = &pkg.db_pool
    {
        sqlx::raw_sql(baseline_sql)
            .execute(pool)
            .await
            .expect("run dvault baseline migration");
    }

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
    (app, temp_dir)
}

#[tokio::test]
async fn test_dvault_setup_and_unlock_flow() {
    let (app, _temp) = setup_dvault_app().await;

    // 1. Initial status: uninitialized, locked
    let req = Request::builder()
        .uri("/api/plugins/dvault/status")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["initialized"], false);
    assert_eq!(val["unlocked"], false);

    // 2. Setup vault with passphrase
    let req = Request::builder()
        .uri("/api/plugins/dvault/setup")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Correct-Horse-Battery-Staple-2026!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["session_token"].is_string());
    assert!(val["box_public_key"].is_string());
    let session_token = val["session_token"].as_str().unwrap().to_string();

    // 3. Status with valid session token: unlocked
    let req = Request::builder()
        .uri("/api/plugins/dvault/status")
        .method("GET")
        .header("x-dvault-session", &session_token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["initialized"], true);
    assert_eq!(val["unlocked"], true);

    // 4. Duplicate setup must be rejected
    let req = Request::builder()
        .uri("/api/plugins/dvault/setup")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Other-Passphrase!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 5. Lock vault
    let req = Request::builder()
        .uri("/api/plugins/dvault/lock")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &session_token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 6. Status after lock: initialized, locked
    let req = Request::builder()
        .uri("/api/plugins/dvault/status")
        .method("GET")
        .header("x-dvault-session", &session_token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["unlocked"], false);

    // 7. Unlock with wrong passphrase -> fails
    let req = Request::builder()
        .uri("/api/plugins/dvault/unlock")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Wrong-Passphrase!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 8. Unlock with correct passphrase -> succeeds
    let req = Request::builder()
        .uri("/api/plugins/dvault/unlock")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Correct-Horse-Battery-Staple-2026!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["session_token"].is_string());
}

#[tokio::test]
async fn test_dvault_entries_and_folders_flow() {
    let (app, _temp) = setup_dvault_app().await;

    // Setup vault
    let req = Request::builder()
        .uri("/api/plugins/dvault/setup")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Vault-Secret-Key-12345!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let token = val["session_token"].as_str().unwrap().to_string();

    // 1. Create a folder
    let req = Request::builder()
        .uri("/api/plugins/dvault/folders")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({ "name": "Work Accounts" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let folder_val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(folder_val["name"], "Work Accounts");
    let folder_id = folder_val["id"].as_i64().unwrap();

    // 2. List folders
    let req = Request::builder()
        .uri("/api/plugins/dvault/folders")
        .method("GET")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let f_list: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(f_list["folders"].as_array().unwrap().len(), 1);

    // 3. Create an entry
    let req = Request::builder()
        .uri("/api/plugins/dvault/entries")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "title": "Corporate GitHub",
            "username": "zen@corp.com",
            "url": "https://github.com",
            "folder_id": folder_id,
            "favorite": true,
            "tags": ["corp", "git"],
            "password": "super-secret-password-xyz!",
            "notes": "Internal developer token",
            "totp": "JBSWY3DPEHPK3PXP"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let entry_val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(entry_val["title"], "Corporate GitHub");
    assert_eq!(entry_val["has_totp"], true);
    let entry_id = entry_val["id"].as_i64().unwrap();

    // 4. List entries (index should not expose password or secret blob)
    let req = Request::builder()
        .uri("/api/plugins/dvault/entries")
        .method("GET")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let entries: Value = serde_json::from_slice(&body).unwrap();
    let arr = entries.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["title"], "Corporate GitHub");
    assert!(arr[0].get("password").is_none());

    // 5. Reveal secret
    let req = Request::builder()
        .uri(format!("/api/plugins/dvault/entries/{entry_id}/reveal"))
        .method("POST")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let secret_val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(secret_val["password"], "super-secret-password-xyz!");
    assert_eq!(secret_val["notes"], "Internal developer token");
    assert_eq!(secret_val["totp"], "JBSWY3DPEHPK3PXP");

    // 6. Compute TOTP code
    let req = Request::builder()
        .uri(format!("/api/plugins/dvault/entries/{entry_id}/totp"))
        .method("POST")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let totp_resp: Value = serde_json::from_slice(&body).unwrap();
    assert!(totp_resp["code"].is_string());
    assert_eq!(totp_resp["code"].as_str().unwrap().len(), 6);
    assert!(totp_resp["seconds_remaining"].is_number());

    // 7. Password generator
    let req = Request::builder()
        .uri("/api/plugins/dvault/generate")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({ "mode": "passphrase", "words": 5 }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let gen_val: Value = serde_json::from_slice(&body).unwrap();
    assert!(gen_val["password"].is_string());
    assert!(gen_val["entropy_bits"].as_f64().unwrap() > 40.0);

    // 8. Delete entry
    let req = Request::builder()
        .uri(format!("/api/plugins/dvault/entries/{entry_id}"))
        .method("DELETE")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 9. Delete folder
    let req = Request::builder()
        .uri(format!("/api/plugins/dvault/folders/{folder_id}"))
        .method("DELETE")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_dvault_passphrase_change_and_archive_flow() {
    let (app, _temp) = setup_dvault_app().await;

    // 1. Setup vault
    let req = Request::builder()
        .uri("/api/plugins/dvault/setup")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Old-Secret-Passphrase-2026!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let token = val["session_token"].as_str().unwrap().to_string();

    // 2. Create entry to archive
    let req = Request::builder()
        .uri("/api/plugins/dvault/entries")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "title": "Email Account",
            "username": "me@dlabs.id",
            "password": "Archive-Secret-Password-1!"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // 3. Export archive
    let req = Request::builder()
        .uri("/api/plugins/dvault/archive/export")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Backup-Passphrase-1234!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let archive_val: Value = serde_json::from_slice(&body).unwrap();
    let archive_str = archive_val["archive"].as_str().unwrap().to_string();
    assert!(!archive_str.is_empty());

    // 4. Import archive (restore)
    let req = Request::builder()
        .uri("/api/plugins/dvault/archive/import")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "passphrase": "Backup-Passphrase-1234!",
            "archive": archive_str
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let import_res: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(import_res["imported"], 1);

    // 5. Change master passphrase
    let req = Request::builder()
        .uri("/api/plugins/dvault/passphrase")
        .method("POST")
        .header("x-dvault-session", &token)
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "current": "Old-Secret-Passphrase-2026!",
            "passphrase": "New-Secret-Passphrase-2027!"
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 6. Lock and verify unlock with old passphrase fails, new passphrase succeeds
    let req = Request::builder()
        .uri("/api/plugins/dvault/lock")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .header("x-dvault-session", &token)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let req = Request::builder()
        .uri("/api/plugins/dvault/unlock")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "Old-Secret-Passphrase-2026!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let req = Request::builder()
        .uri("/api/plugins/dvault/unlock")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "passphrase": "New-Secret-Passphrase-2027!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
