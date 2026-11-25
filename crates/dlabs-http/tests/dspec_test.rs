#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_legacy::LegacyForwarder;
use dlabs_legacy::ownership::{ModuleState, OwnershipMap};
use dlabs_plugin_host::permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DSPEC_WASM: &[u8] = include_bytes!("../../../plugins/DSpec/server/backend.wasm");

async fn setup_app() -> (axum::Router, tempfile::TempDir, Arc<PluginHostManager>) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Create storage and packages directories
    std::fs::create_dir_all(workspace_root.join("storage").join("dspec")).expect("storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dspec")).expect("pkg dir");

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

    // Shared permissions for DSpec guest package
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        core: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.http.insert("*".to_string());
    perms.packages.insert("*".to_string());
    perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.files.push(FileScopePermission {
        scope: "storage".to_string(),
        access: FileAccess::ReadWrite,
    });
    perms.files.push(FileScopePermission {
        scope: "projects".to_string(),
        access: FileAccess::ReadWrite,
    });
    for prog in ["git", "php"] {
        perms.process.push(ProcessPermission {
            program: prog.to_string(),
            args: ProcessArgs::Any,
        });
    }

    // Load DSpec WASM
    manager
        .load_package_with_options(
            "dspec",
            "1.0.0",
            DSPEC_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dspec package");

    let dspec_sql = include_str!("../../../plugins/DSpec/server/migrations/0001_baseline.sql");
    let dspec_pkg = manager.get_package("dspec").await.expect("dspec loaded");
    let dspec_pool = dspec_pkg.db_pool.clone().expect("dspec db pool");
    sqlx::raw_sql(dspec_sql)
        .execute(&dspec_pool)
        .await
        .expect("run dspec baseline migration");

    let ownership_content =
        std::fs::read_to_string("crates/dlabs-legacy/ownership.toml").unwrap_or_else(|_| {
            std::fs::read_to_string("../../crates/dlabs-legacy/ownership.toml").unwrap_or_default()
        });
    let ownership = Arc::new(OwnershipMap::from_toml_str(&ownership_content).unwrap_or_default());
    let forwarder = Arc::new(LegacyForwarder::new(8000));

    let state = dlabs_http::router::AppState::new(forwarder, ownership, 8000, Vec::new())
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager.clone());

    let app = dlabs_http::router::create_app(state);
    (app, temp_dir, manager)
}

#[tokio::test]
async fn test_dspec_ownership_and_wasm_host_integration() {
    let (app, _temp_dir, _manager) = setup_app().await;

    // 1. Verify Strangler ownership
    let ownership_content =
        std::fs::read_to_string("crates/dlabs-legacy/ownership.toml").unwrap_or_else(|_| {
            std::fs::read_to_string("../../crates/dlabs-legacy/ownership.toml").unwrap_or_default()
        });
    let ownership = OwnershipMap::from_toml_str(&ownership_content).unwrap();
    assert_eq!(
        ownership.resolve("GET", "/api/plugins/dspec/projects", &[]).state,
        ModuleState::Rust
    );
    assert_eq!(
        ownership.resolve("POST", "/api/plugins/dspec/projects", &[]).state,
        ModuleState::Rust
    );
    assert_eq!(
        ownership.resolve_mailbox("dspec", "", &[]),
        ModuleState::Rust
    );

    // 2. Test HTTP routes through Strangler Proxy Router & Guest WASM
    // 2a. GET /api/plugins/dspec/projects
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dspec/projects")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(val.get("projects").is_some());

    // 2b. POST /api/plugins/dspec/projects
    let new_project = json!({
        "name": "Enterprise Mesh Project",
        "creator": "steward-zen",
        "repo_fingerprint": "repo-fp-100",
        "repo_path": "/Users/zen/Dlabs/DApps/core"
    });
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dspec/projects")
        .header("content-type", "application/json")
        .body(Body::from(new_project.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(val["ok"], true);
    let project_uid = val["project"]["project_uid"].as_str().unwrap().to_string();

    // 2c. GET /api/plugins/dspec/projects/{project}/tree
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dspec/projects/{project_uid}/tree"))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2d. POST /api/plugins/dspec/projects/{project}/docs
    let new_doc = json!({
        "kind": "doc",
        "doc_type": "srs",
        "title": "Mesh Architecture SRS",
        "path": "docs/mesh.md",
        "content": "# Mesh SRS Specification\n\nFull P2P mesh details."
    });
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/plugins/dspec/projects/{project_uid}/docs"))
        .header("content-type", "application/json")
        .body(Body::from(new_doc.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(val["ok"], true);
    let entity_id = val["doc"]["entity_id"].as_str().unwrap().to_string();

    // 2e. GET /api/plugins/dspec/projects/{project}/docs/{entity}
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dspec/projects/{project_uid}/docs/{entity_id}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2f. GET /api/plugins/dspec/invites
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dspec/invites")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2g. GET /api/plugins/dspec/tasks
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dspec/tasks")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
