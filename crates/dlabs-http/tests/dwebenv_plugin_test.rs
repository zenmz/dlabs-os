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
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DWEBENV_WASM: &[u8] = include_bytes!("../../../plugins/DWebEnv/server/backend.wasm");

async fn setup_dwebenv_app() -> (axum::Router, tempfile::TempDir, sqlx::SqlitePool) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Ensure storage and packages directories exist
    std::fs::create_dir_all(workspace_root.join("storage").join("dwebenv")).expect("create storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("dwebenv")).expect("create package dir");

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

    // Define DWebEnv permissions
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        core: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.http.insert("*".to_string());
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
    perms.files.push(FileScopePermission {
        scope: "home".to_string(),
        access: FileAccess::ReadWrite,
    });

    for prog in [
        "elevated",
        "nginx",
        "supervisorctl",
        "supervisord",
        "mkcert",
        "brew",
        "php",
        "php-fpm",
        "redis-cli",
        "mysql",
        "mariadb",
        "psql",
        "git",
        "composer",
        "npm",
        "npx",
        "open",
        "tail",
        "ps",
    ] {
        perms.process.push(ProcessPermission {
            program: prog.to_string(),
            args: ProcessArgs::Any,
        });
    }

    // Load DWebEnv package component
    manager
        .load_package_with_options(
            "dwebenv",
            "1.0.0",
            DWEBENV_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dwebenv package");

    // Run baseline migration into package database
    let baseline_sql = include_str!("../../../plugins/DWebEnv/server/migrations/0001_baseline.sql");
    let package_opt = manager.get_package("dwebenv").await;
    let pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("dwebenv db pool");

    sqlx::raw_sql(baseline_sql)
        .execute(&pool)
        .await
        .expect("run dwebenv baseline migration");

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
async fn test_dwebenv_mcp_discovery_and_tools() {
    let (app, _temp, _pool) = setup_dwebenv_app().await;

    // 1. GET /api/plugins/dwebenv/mcp
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/mcp")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(val["globalEnabled"], true);
    let tools = val["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 45);

    // Verify key MCP tools are registered with appropriate confirm guards
    let hosts_remove_tool = tools
        .iter()
        .find(|t| t["name"] == "dwebenv.hosts_remove")
        .expect("dwebenv.hosts_remove tool present");
    assert_eq!(hosts_remove_tool["destructive"], true);

    let project_delete_tool = tools
        .iter()
        .find(|t| t["name"] == "dwebenv.project_delete")
        .expect("dwebenv.project_delete tool present");
    assert_eq!(project_delete_tool["destructive"], true);

    let list_projects_tool = tools
        .iter()
        .find(|t| t["name"] == "dwebenv.list_projects")
        .expect("dwebenv.list_projects tool present");
    assert_eq!(list_projects_tool["destructive"], false);
}

#[tokio::test]
async fn test_dwebenv_workspaces_and_projects_crud() {
    let (app, _temp, _pool) = setup_dwebenv_app().await;

    // 1. Initially empty workspaces
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/workspaces")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val.as_array().map(|a| a.len()), Some(0));

    // 2. Create workspace
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/workspaces")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "slug": "main-workspace",
                "name": "Main Workspace",
                "description": "Primary workspace"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let ws: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let ws_id = ws["id"].as_i64().expect("workspace id");
    assert_eq!(ws["name"], "Main Workspace");
    assert_eq!(ws["slug"], "main-workspace");

    // 3. Create project in workspace
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/projects")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "workspace_id": ws_id,
                "name": "Test App",
                "php_version": "8.2",
                "db_engine": "mariadb",
                "description": "Sample Laravel project"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let proj: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let proj_id = proj["id"].as_i64().expect("project id");
    assert_eq!(proj["name"], "Test App");

    // 4. Retrieve single project
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dwebenv/projects/{proj_id}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let retrieved: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(retrieved["name"], "Test App");

    // 5. Update project
    let req = Request::builder()
        .method("PUT")
        .uri(format!("/api/plugins/dwebenv/projects/{proj_id}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "Updated App",
                "description": "Updated project description"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let updated: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(updated["name"], "Updated App");
    assert_eq!(updated["description"], "Updated project description");

    // 6. List projects in workspace
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dwebenv/projects?workspace_id={ws_id}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let list: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(list.as_array().map(|a| a.len()), Some(1));
}

#[tokio::test]
async fn test_dwebenv_dashboard_services_and_env_global() {
    let (app, _temp, _pool) = setup_dwebenv_app().await;

    // 1. GET /api/plugins/dwebenv/dashboard/services/status
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/dashboard/services/status")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let status_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(status_val["statuses"].is_object());

    // 2. GET /api/plugins/dwebenv/dashboard/env-global
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/dashboard/env-global")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let env_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(env_val["variables"].is_object());

    // 3. POST /api/plugins/dwebenv/dashboard/env-global
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/dashboard/env-global")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "key": "APP_ENV",
                "value": "local"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 4. GET /api/plugins/dwebenv/dashboard/env-global (verify persisted)
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/dashboard/env-global")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let updated_env: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let vars = updated_env["variables"].as_object().expect("variables map");
    assert_eq!(vars.len(), 1);
    assert_eq!(vars.get("APP_ENV").and_then(|v| v.as_str()), Some("local"));
}

#[tokio::test]
async fn test_dwebenv_hosts_and_stacks_presets() {
    let (app, _temp, _pool) = setup_dwebenv_app().await;

    // 1. GET /api/plugins/dwebenv/dashboard/hosts
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/dashboard/hosts")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let hosts_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(hosts_val["entries"].is_array());

    // 2. GET /api/plugins/dwebenv/stack-presets
    let req = Request::builder()
        .method("GET")
        .uri("/api/plugins/dwebenv/stack-presets")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let presets_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let presets = presets_val.as_array().expect("presets array");
    assert!(presets.iter().any(|p| p["key"] == "laravel"));
    assert!(presets.iter().any(|p| p["key"] == "vite-react"));
    assert!(presets.iter().any(|p| p["key"] == "nextjs"));
}

#[tokio::test]
async fn test_dwebenv_graph_and_edges() {
    let (app, _temp, _pool) = setup_dwebenv_app().await;

    // 1. Create workspace
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/workspaces")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "slug": "dev-space", "name": "Dev Space" }).to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let ws: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let ws_id = ws["id"].as_i64().unwrap();

    // 2. Initially graph is empty for this workspace
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dwebenv/graph?workspace_id={ws_id}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let graph: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(graph["nodes"].as_array().map(|a| a.len()), Some(0));
    assert_eq!(graph["edges"].as_array().map(|a| a.len()), Some(0));

    // 3. Create two projects
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/projects")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "workspace_id": ws_id,
                "name": "Frontend App",
                "php_version": "8.2"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let p1: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let p1_id = p1["id"].as_i64().unwrap();

    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/projects")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "workspace_id": ws_id,
                "name": "Backend App",
                "php_version": "8.2"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let p2: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let p2_id = p2["id"].as_i64().unwrap();

    // 4. Connect Frontend -> Backend via edge
    let req = Request::builder()
        .method("POST")
        .uri("/api/plugins/dwebenv/edges")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "from_project_id": p1_id,
                "to_project_id": p2_id,
                "kind": "internal_api",
                "nginx_path": "/api",
                "target_url": "http://127.0.0.1:8080"
            })
            .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // 5. Graph now has 2 nodes and 1 edge
    let req = Request::builder()
        .method("GET")
        .uri(format!("/api/plugins/dwebenv/graph?workspace_id={ws_id}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let graph: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(graph["nodes"].as_array().map(|a| a.len()), Some(2));
    assert_eq!(graph["edges"].as_array().map(|a| a.len()), Some(1));
}
