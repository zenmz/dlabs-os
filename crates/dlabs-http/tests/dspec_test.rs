#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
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

    let state = dlabs_http::router::AppState::new()
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager.clone());

    let app = dlabs_http::router::create_app(state);
    (app, temp_dir, manager)
}

#[tokio::test]
async fn test_dspec_ownership_and_wasm_host_integration() {
    let (app, _temp_dir, _manager) = setup_app().await;

    // Test HTTP routes through Guest WASM
    // 1. GET /api/plugins/dspec/projects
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

#[tokio::test]
async fn fold_version_moves_only_through_rebuild_and_catch_up_reconciles() {
    use sqlx::Row;

    let (app, _temp, manager) = setup_app().await;
    let post = |app: axum::Router, uri: String, body: Value| async move {
        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = resp.status();
        let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        (status, body)
    };

    let (status, body) = post(
        app.clone(),
        "/api/plugins/dspec/projects".into(),
        json!({ "name": "Fold Project", "creator": "steward-zen", "repo_fingerprint": "fp-fold" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let project = body["project"]["project_uid"].as_str().unwrap().to_string();
    let pool = manager.get_package("dspec").await.unwrap().db_pool.clone().unwrap();

    // A first sync rebuilds from nothing: only a rebuild may move the version.
    let (status, body) = post(app.clone(), format!("/api/plugins/dspec/projects/{project}/sync"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["fold_version"], 2);
    assert_eq!(body["rebuilt"], true);

    // An older projection is refused by a plain fold, and the version does not move.
    sqlx::query("UPDATE dspec_fold_meta SET fold_version = 1, rebuild_reason = NULL WHERE project_uid = ?")
        .bind(&project)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/steward/run"),
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["key"], "dspec.errors.rebuild_required");
    let version: i64 = sqlx::query("SELECT fold_version FROM dspec_fold_meta WHERE project_uid = ?")
        .bind(&project)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(version, 1);

    // An aborted rebuild note is reported and stays in place.
    sqlx::query("INSERT OR REPLACE INTO dspec_preferences (project_uid, key, value) VALUES (?, 'rebuild_aborted', 'store kernel lebih kecil')")
        .bind(&project)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/steward/run"),
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["message"].as_str().unwrap().contains("store kernel lebih kecil"));
    let note: String = sqlx::query("SELECT value FROM dspec_preferences WHERE project_uid = ? AND key = 'rebuild_aborted'")
        .bind(&project)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(note, "store kernel lebih kecil");

    // A pending migration blocks the rebuild instead of writing a half projection.
    sqlx::query("DELETE FROM dspec_preferences WHERE project_uid = ? AND key = 'rebuild_aborted'")
        .bind(&project)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR REPLACE INTO dspec_preferences (project_uid, key, value) VALUES (?, 'migrations_pending', '1')")
        .bind(&project)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = post(app.clone(), format!("/api/plugins/dspec/projects/{project}/sync"), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["key"], "dspec.errors.migrations_pending");

    // Clear the block: sync folds to the current version again.
    sqlx::query("DELETE FROM dspec_preferences WHERE project_uid = ? AND key = 'migrations_pending'")
        .bind(&project)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = post(app.clone(), format!("/api/plugins/dspec/projects/{project}/sync"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["fold_version"], 2);

    // Catch-up closes a run that stopped before its result was recorded, once.
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO dspec_audit_runs (corr_id, caller, project_uid, project_ref, materials, state, reason, created_at, updated_at) \
         VALUES ('corr-fold-1', 'owner', ?, '{\"project_uid\":\"x\"}', '[]', 'running', 'private', ?, ?)",
    )
    .bind(&project)
    .bind(&now)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();
    let output = manager.dispatch_job("dspec", "catch-up", "{}").await.expect("catch-up job");
    let report: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["reconciled"], 1, "{report}");
    let row = sqlx::query("SELECT state, reason FROM dspec_audit_runs WHERE corr_id = 'corr-fold-1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>(0), "rejected");
    assert_eq!(row.get::<String, _>(1), "Project ini ditandai privat.");

    let output = manager.dispatch_job("dspec", "catch-up", "{}").await.expect("catch-up job");
    let report: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["reconciled"], 0, "a closed run must not be reopened");
}
