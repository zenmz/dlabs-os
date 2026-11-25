#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_legacy::LegacyForwarder;
use dlabs_legacy::ownership::OwnershipMap;
use dlabs_plugin_host::permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use dlabs_plugin_sdk::extensions::code_workbench::*;
use dlabs_plugin_sdk::extensions::project_tracker::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DPROJECT_WASM: &[u8] = include_bytes!("../../../plugins/DProject/server/backend.wasm");
const DCODE_WASM: &[u8] = include_bytes!("../../../plugins/DCode/server/backend.wasm");

async fn setup_app() -> (axum::Router, tempfile::TempDir, Arc<PluginHostManager>) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Create storage and packages directories
    std::fs::create_dir_all(workspace_root.join("storage").join("dproject")).expect("storage dir");
    std::fs::create_dir_all(workspace_root.join("storage").join("dcode")).expect("storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dproject")).expect("pkg dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dcode")).expect("pkg dir");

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

    // Shared permissions for guest packages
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

    // 1. Load DProject
    manager
        .load_package_with_options(
            "dproject",
            "3.2.0",
            DPROJECT_WASM,
            Some(PackageLimits::default()),
            Some(perms.clone()),
            None,
        )
        .await
        .expect("load dproject package");

    let dproject_sql = include_str!("../../../plugins/DProject/server/migrations/0001_baseline.sql");
    let dproject_pkg = manager.get_package("dproject").await.expect("dproject loaded");
    let dproject_pool = dproject_pkg.db_pool.clone().expect("dproject db pool");
    sqlx::raw_sql(dproject_sql)
        .execute(&dproject_pool)
        .await
        .expect("run dproject baseline migration");

    // 2. Load DCode
    manager
        .load_package_with_options(
            "dcode",
            "1.2.0",
            DCODE_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dcode package");

    let dcode_sql = include_str!("../../../plugins/DCode/server/migrations/0001_baseline.sql");
    let dcode_pkg = manager.get_package("dcode").await.expect("dcode loaded");
    let dcode_pool = dcode_pkg.db_pool.clone().expect("dcode db pool");
    sqlx::raw_sql(dcode_sql)
        .execute(&dcode_pool)
        .await
        .expect("run dcode baseline migration");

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
async fn test_dproject_and_dcode_loaded_and_extension_points() {
    let (_app, _temp, manager) = setup_app().await;

    // 1. Verify DCode code-workbench extension point dispatch
    let open_req = OpenRepoRequest {
        repo_path: "/workspace/core".to_string(),
    };
    let open_json = serde_json::to_string(&open_req).unwrap();
    let res = manager
        .dispatch_extension("dcode", POINT_CODE_WORKBENCH, "open_repo", &open_json)
        .await
        .expect("call dcode open_repo");
    let open_res: OpenRepoResponse = serde_json::from_str(&res).unwrap();
    assert!(open_res.project_id > 0);

    let push_req = PushTaskRequest {
        repo_path: "/workspace/core".to_string(),
        title: "Migrate DProject and DCode to Rust".to_string(),
        description: Some("Implement extension contracts".to_string()),
        external_ref: "task-dp-1".to_string(),
    };
    let push_json = serde_json::to_string(&push_req).unwrap();
    let res = manager
        .dispatch_extension("dcode", POINT_CODE_WORKBENCH, "push_task", &push_json)
        .await
        .expect("call dcode push_task");
    let push_res: PushTaskResponse = serde_json::from_str(&res).unwrap();
    assert!(push_res.created);

    // 2. Verify DProject project-tracker extension point dispatch
    let tr_req = TrackerForRequest {
        repo_path: "/workspace/core".to_string(),
    };
    let tr_json = serde_json::to_string(&tr_req).unwrap();
    let res = manager
        .dispatch_extension("dproject", POINT_PROJECT_TRACKER, "tracker_for", &tr_json)
        .await
        .expect("call dproject tracker_for");
    let tr_res: TrackerForResponse = serde_json::from_str(&res).unwrap();
    // Initially no project has this repo_path
    assert!(tr_res.tracker.is_none());

    // Upsert task creates project and task
    let up_req = UpsertTaskRequest {
        repo_path: "/workspace/core".to_string(),
        task_ref: Some("task-tracker-1".to_string()),
        container_ref: None,
        changes: TaskChanges {
            title: Some("Core Migration".to_string()),
            description: Some("Unified platform".to_string()),
            status: Some("in_progress".to_string()),
            extra: Default::default(),
        },
    };
    let up_json = serde_json::to_string(&up_req).unwrap();
    let res = manager
        .dispatch_extension("dproject", POINT_PROJECT_TRACKER, "upsert_task", &up_json)
        .await
        .expect("call dproject upsert_task");
    let up_res: UpsertTaskResponse = serde_json::from_str(&res).unwrap();
    assert!(up_res.result.is_some());
    let u_item = up_res.result.unwrap();
    assert!(u_item.created);
    assert_eq!(u_item.ref_id, "task-tracker-1");

    // Second tracker_for now finds the newly created project
    let res = manager
        .dispatch_extension("dproject", POINT_PROJECT_TRACKER, "tracker_for", &tr_json)
        .await
        .expect("call dproject tracker_for");
    let tr_res2: TrackerForResponse = serde_json::from_str(&res).unwrap();
    assert!(tr_res2.tracker.is_some());
    assert_eq!(tr_res2.tracker.unwrap().name, "core");

    // 3. Plant work into DProject
    let plant_req = PlantWorkRequest {
        repo_path: "/workspace/core".to_string(),
        origin_ref: "plan-v1".to_string(),
        rows: vec![
            PlantRow {
                key: "m1".to_string(),
                row_type: "module".to_string(),
                name: "Module Alpha".to_string(),
                description: None,
                parent: None,
            },
            PlantRow {
                key: "t1".to_string(),
                row_type: "task".to_string(),
                name: "Task Alpha 1".to_string(),
                description: None,
                parent: Some("m1".to_string()),
            },
        ],
    };
    let plant_json = serde_json::to_string(&plant_req).unwrap();
    let res = manager
        .dispatch_extension("dproject", POINT_PROJECT_TRACKER, "plant_work", &plant_json)
        .await
        .expect("call dproject plant_work");
    let plant_res: PlantWorkResponse = serde_json::from_str(&res).unwrap();
    assert!(plant_res.result.unwrap().created);

    // 4. Query work status
    let work_req = WorkForRequest {
        repo_path: "/workspace/core".to_string(),
        refs: vec!["plan-v1:t1".to_string()],
    };
    let work_json = serde_json::to_string(&work_req).unwrap();
    let res = manager
        .dispatch_extension("dproject", POINT_PROJECT_TRACKER, "work_for", &work_json)
        .await
        .expect("call dproject work_for");
    let work_res: WorkForResponse = serde_json::from_str(&res).unwrap();
    assert_eq!(work_res.work.unwrap()[0].name.as_deref(), Some("Task Alpha 1"));
}

#[tokio::test]
async fn test_http_routes_dispatch_parity() {
    let (app, _temp, _manager) = setup_app().await;

    // 1. GET /api/plugins/dproject/portfolio
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dproject/portfolio")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 2. POST /api/plugins/dproject/projects
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dproject/projects")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "Integration Project",
                "description": "Cross-package testing",
                "repo_path": "/workspace/integ"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["name"], "Integration Project");

    // 3. GET /api/plugins/dproject/projects
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dproject/projects")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let list: Vec<Value> = serde_json::from_slice(&body).unwrap();
    assert!(!list.is_empty());

    // 4. GET /api/plugins/dcode/projects
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dcode/projects")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
