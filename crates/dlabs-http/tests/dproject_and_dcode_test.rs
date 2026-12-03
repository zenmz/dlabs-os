#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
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
    setup_app_with_agent(None).await
}

async fn setup_app_with_agent(agent_base_url: Option<String>) -> (axum::Router, tempfile::TempDir, Arc<PluginHostManager>) {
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
        agent_base_url,
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));
    manager.register_dispatcher().await;

    // Shared permissions for guest packages
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        core: true,
        p2p: true,
        ..Default::default()
    };
    perms.mailboxes.insert("dproject-sync".to_string());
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

    let dproject_m1 = include_str!("../../../plugins/DProject/server/migrations/0001_baseline.sql");
    let dproject_m2 = include_str!("../../../plugins/DProject/server/migrations/0002_schedule_baseline_curve.sql");
    let dproject_m3 = include_str!("../../../plugins/DProject/server/migrations/0003_people_endpoint_and_deps.sql");
    let dproject_m4 = include_str!("../../../plugins/DProject/server/migrations/0004_notices_mailbox_unique.sql");
    let dproject_m4b = include_str!("../../../plugins/DProject/server/migrations/0004_due_reminders_key.sql");
    let dproject_m5 = include_str!("../../../plugins/DProject/server/migrations/0005_dp0_local_routes.sql");
    let dproject_m6 = include_str!("../../../plugins/DProject/server/migrations/0006_dp1_sharing_sync.sql");
    let dproject_m7 = include_str!("../../../plugins/DProject/server/migrations/0007_dp2_authors.sql");
    let dproject_m8 = include_str!("../../../plugins/DProject/server/migrations/0008_dp3_inbox.sql");
    let dproject_m9 = include_str!("../../../plugins/DProject/server/migrations/0009_dp4_comment_sync.sql");
    let dproject_pkg = manager.get_package("dproject").await.expect("dproject loaded");
    let dproject_pool = dproject_pkg.db_pool.clone().expect("dproject db pool");
    for sql in [
        dproject_m1,
        dproject_m2,
        dproject_m3,
        dproject_m4,
        dproject_m4b,
        dproject_m5,
        dproject_m6,
        dproject_m7,
        dproject_m8,
        dproject_m9,
    ] {
        sqlx::raw_sql(sql)
            .execute(&dproject_pool)
            .await
            .expect("run dproject migration");
    }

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

    let dcode_migrations = [
        include_str!("../../../plugins/DCode/server/migrations/0001_baseline.sql"),
        include_str!("../../../plugins/DCode/server/migrations/0002_add_peer_due_to_dcode_tasks.sql"),
        include_str!("../../../plugins/DCode/server/migrations/0003_add_provider_to_dcode_tasks.sql"),
        include_str!("../../../plugins/DCode/server/migrations/0004_agent_heartbeats.sql"),
        include_str!("../../../plugins/DCode/server/migrations/0005_personas_effort_and_planner.sql"),
        include_str!("../../../plugins/DCode/server/migrations/0006_follow_dcode_ai_engines.sql"),
    ];
    let dcode_pkg = manager.get_package("dcode").await.expect("dcode loaded");
    let dcode_pool = dcode_pkg.db_pool.clone().expect("dcode db pool");
    for sql in dcode_migrations {
        sqlx::raw_sql(sql)
            .execute(&dcode_pool)
            .await
            .expect("run dcode migration");
    }

    let state = dlabs_http::router::AppState::new()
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

#[tokio::test]
async fn test_dproject_u5_1_schedule_deps_baseline_holidays_and_curve_sqlite() {
    let (app, _temp, _manager) = setup_app().await;

    let call = |method: &str, uri: &str, body: Option<Value>| {
        let app = app.clone();
        let method = method.to_string();
        let uri = uri.to_string();
        async move {
            let req = Request::builder()
                .method(method.as_str())
                .uri(uri.as_str())
                .header("content-type", "application/json")
                .body(match body {
                    Some(v) => Body::from(v.to_string()),
                    None => Body::empty(),
                })
                .unwrap();
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let val: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, val)
        }
    };

    // 1. Holidays SQLite CRUD & duplicate guard
    let (st, h_val) = call("POST", "/api/plugins/dproject/holidays", Some(json!({ "date": "2026-08-17", "label": "RI" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let hid = h_val["holiday"]["id"].as_i64().unwrap();
    let (st, _) = call("POST", "/api/plugins/dproject/holidays", Some(json!({ "date": "2026-08-17", "label": "Dup" }))).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // 2. People with p2p_endpoint_id + Projects + Modules + Tasks
    let (st, pic) = call("POST", "/api/plugins/dproject/people", Some(json!({ "name": "Dina", "p2p_endpoint_id": "ep-dina" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(pic["p2p_endpoint_id"], "ep-dina");
    let pid_pic = pic["id"].as_i64().unwrap();

    let (st, proj1) = call("POST", "/api/plugins/dproject/projects", Some(json!({ "name": "SQLite Parity", "start_date": "2026-08-01", "end_date": "2026-08-31", "workdays": "127" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let p1 = proj1["id"].as_i64().unwrap();

    let (st, proj2) = call("POST", "/api/plugins/dproject/projects", Some(json!({ "name": "Other Proj" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let p2 = proj2["id"].as_i64().unwrap();

    let (_, m1) = call("POST", &format!("/api/plugins/dproject/projects/{p1}/modules"), Some(json!({ "name": "M1" }))).await;
    let m1_id = m1["id"].as_i64().unwrap();
    let (_, m2) = call("POST", &format!("/api/plugins/dproject/projects/{p2}/modules"), Some(json!({ "name": "M2" }))).await;
    let m2_id = m2["id"].as_i64().unwrap();

    let (_, t1) = call("POST", &format!("/api/plugins/dproject/modules/{m1_id}/tasks"), Some(json!({ "title": "T1", "start_date": "2026-08-14", "due_date": "2026-08-15", "assignee_id": pid_pic }))).await;
    let t1_id = t1["id"].as_i64().unwrap();
    let (_, t2) = call("POST", &format!("/api/plugins/dproject/modules/{m1_id}/tasks"), Some(json!({ "title": "T2", "start_date": "2026-08-16", "due_date": "2026-08-18", "assignee_id": pid_pic }))).await;
    let t2_id = t2["id"].as_i64().unwrap();
    let (_, t_other) = call("POST", &format!("/api/plugins/dproject/modules/{m2_id}/tasks"), Some(json!({ "title": "Other", "start_date": "2026-08-14", "due_date": "2026-08-15" }))).await;
    let t_other_id = t_other["id"].as_i64().unwrap();

    // 3. Dependencies SQLite roundtrip & cycle/cross-project rejection
    let (st, _) = call("PUT", &format!("/api/plugins/dproject/tasks/{t2_id}/dependencies"), Some(json!({ "ids": [t_other_id] }))).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, dep_ok) = call("PUT", &format!("/api/plugins/dproject/tasks/{t2_id}/dependencies"), Some(json!({ "ids": [{ "id": t1_id, "type": "FS", "lag_days": 0 }] }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dep_ok["depends_on"][0]["id"], t1_id);
    let (st, _) = call("PUT", &format!("/api/plugins/dproject/tasks/{t1_id}/dependencies"), Some(json!({ "ids": [t2_id] }))).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // 4. Cascade preview + apply skipping 2026-08-17 holiday
    let (st, prev) = call("POST", &format!("/api/plugins/dproject/tasks/{t1_id}/schedule/preview"), Some(json!({ "start_date": "2026-08-15", "due_date": "2026-08-16" }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(prev["moves"].as_array().unwrap().len(), 1);
    assert_eq!(prev["moves"][0]["to"]["start_date"], "2026-08-18");

    // Capture baseline rev 1, apply cascade, then capture rev 2
    let (st, _) = call("POST", &format!("/api/plugins/dproject/projects/{p1}/baseline"), Some(json!({ "label": "R1" }))).await;
    assert_eq!(st, StatusCode::OK);
    let (st, casc) = call("PUT", &format!("/api/plugins/dproject/tasks/{t1_id}/schedule"), Some(json!({ "start_date": "2026-08-15", "due_date": "2026-08-16", "cascade": true }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(casc["moved"], 1);
    let (st, b2) = call("POST", &format!("/api/plugins/dproject/projects/{p1}/baseline"), Some(json!({ "label": "R2" }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(b2["baselines"][0]["revision"], 2);

    // 5. Batch schedule
    let (st, batch) = call("POST", &format!("/api/plugins/dproject/projects/{p1}/tasks/schedule-batch"), Some(json!({ "moves": [{ "task_id": t2_id, "start_date": "2026-08-19", "due_date": "2026-08-21" }] }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(batch["tasks"], 1);

    // 6. Curve points unset plan_percent remains NULL (deviation: null)
    let (st, _) = call("PUT", &format!("/api/plugins/dproject/projects/{p1}"), Some(json!({ "start_date": "2026-08-01", "end_date": "2026-08-31" }))).await;
    assert_eq!(st, StatusCode::OK);
    let (st, regen) = call("POST", &format!("/api/plugins/dproject/projects/{p1}/curve-points/regenerate"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(regen["points"][0]["plan_percent"].is_null());
    let (st, upd_c) = call("PUT", &format!("/api/plugins/dproject/projects/{p1}/curve-points"), Some(json!({
        "points": [{ "period_index": 0, "plan_percent": null, "actual_percent": 15.0 }]
    }))).await;
    assert_eq!(st, StatusCode::OK);
    assert!(upd_c["points"][0]["plan_percent"].is_null());
    assert!(upd_c["summary"]["deviation"].is_null());

    // Delete holiday cleanly
    let (st, _) = call("DELETE", &format!("/api/plugins/dproject/holidays/{hid}"), None).await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn notices_from_the_mailbox_are_kept_listed_and_drained() {
    let (app, _temp, manager) = setup_app().await;
    // The replies must be idempotent by mailbox id; the fixture proves the index the guest relies on exists.
    let pool = manager.get_package("dproject").await.unwrap().db_pool.clone().unwrap();
    let indexes: Vec<(String,)> =
        sqlx::query_as("SELECT name FROM sqlite_master WHERE type='index' AND tbl_name='dproject_notices'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(
        indexes.iter().any(|(name,)| name == "dproject_notices_mailbox_id_unique"),
        "notices migration missing: {indexes:?}"
    );
    let mailbox_id = "dproject-due-1-task_due-2026-12-01";
    let frame = json!({
        "type": "mailbox",
        "app": "dproject",
        "msg_type": "task_due",
        "id": mailbox_id,
        "sender": "peer-endpoint",
        "payload": json!({ "title": "Tugas jatuh tempo", "body": "Cek hari ini", "from": "Budi" }).to_string(),
    });
    assert!(manager.dispatch_p2p_frame(&frame).await.unwrap() >= 1, "DProject must own the dproject mailbox");
    // At-least-once delivery: the second copy is a no-op, and an unknown kind is ignored.
    manager.dispatch_p2p_frame(&frame).await.unwrap();
    let unknown = json!({
        "type": "mailbox", "app": "dproject", "msg_type": "chat_typing", "id": "x", "sender": "peer-endpoint",
        "payload": json!({ "title": "bukan notifikasi" }).to_string(),
    });
    manager.dispatch_p2p_frame(&unknown).await.unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dproject/p2p/notices")
                .header("x-dlabsos-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let notices = body["notices"].as_array().expect("notices array");
    assert_eq!(notices.len(), 1, "{body}");
    assert_eq!(notices[0]["mailbox_id"], mailbox_id);
    assert_eq!(notices[0]["type"], "task_due");
    assert_eq!(notices[0]["payload"]["title"], "Tugas jatuh tempo");
    assert_eq!(notices[0]["read"], false);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/plugins/dproject/p2p/notices/{mailbox_id}"))
                .header("x-dlabsos-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dproject/p2p/notices")
                .header("x-dlabsos-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["notices"].as_array().unwrap().len(), 0);

    // DP3: the mailbox notice was also archived in dproject_inbox and can be listed/marked read.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dproject/inbox")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let inbox_body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(inbox_body["unread"], 1);
    assert_eq!(inbox_body["items"][0]["kind"], "message");
    assert_eq!(inbox_body["items"][0]["title"], "Tugas jatuh tempo");

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dproject/inbox/read")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "all": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let read_res: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(read_res["marked"], 1);
}

#[tokio::test]
async fn a_task_picks_its_provider_and_the_worker_holds_the_session() {
    use sqlx::Row;

    let health_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let health_addr = health_listener.local_addr().unwrap();
    let health_app = axum::Router::new().route(
        "/healthz",
        axum::routing::get(|| async {
            axum::Json(json!({
                "providers": {
                    "claude": { "available": true },
                    "agy": { "available": true },
                    "codex": { "available": true }
                }
            }))
        }),
    );
    tokio::spawn(async move {
        let _ = axum::serve(health_listener, health_app).await;
    });

    let (app, temp, manager) = setup_app_with_agent(Some(format!("http://{health_addr}"))).await;
    let call = |app: axum::Router, method: &'static str, uri: String, body: Option<Value>| async move {
        let mut request = Request::builder().method(method).uri(uri).header("x-dlabsos-request", "true");
        let body = match body {
            Some(value) => {
                request = request.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let resp = app.oneshot(request.body(body).unwrap()).await.unwrap();
        let status = resp.status();
        let value: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        (status, value)
    };
    let pool = manager.get_package("dcode").await.unwrap().db_pool.clone().unwrap();
    let repo_dir = temp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();
    sqlx::query("INSERT INTO projects (id, name, slug, path, created_at, updated_at) VALUES (1, 'Shop', 'shop', ?, datetime('now'), datetime('now'))")
        .bind(repo_dir.to_string_lossy().as_ref())
        .execute(&pool)
        .await
        .unwrap();

    let (status, created) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/tasks".into(),
        Some(json!({ "project_id": 1, "title": "Provider task" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let task = &created["task"];
    assert!(task["provider"].is_null(), "a task without a provider follows DCode AI: {created}");
    let id = task["id"].as_i64().unwrap();
    let base = format!("/api/plugins/dcode/tasks/{id}");

    // Only known DCode AI engines are accepted (`agy` was renamed `antigravity`).
    let (status, _) = call(app.clone(), "PATCH", base.clone(), Some(json!({ "provider": "gpt" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, updated) = call(app.clone(), "PATCH", base.clone(), Some(json!({ "provider": "antigravity" }))).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["task"]["provider"], "antigravity");

    // A task must be `todo` and configured before a worker may claim it.
    let (status, _) = call(
        app.clone(),
        "PATCH",
        base.clone(),
        Some(json!({ "is_configured": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, claimed_resp) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/agent/tasks/{id}/claim"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{claimed_resp}");
    let claimed = &claimed_resp["task"];
    assert_eq!(claimed["status"], "running");
    assert_eq!(claimed["provider"], "antigravity");
    assert_eq!(claimed["run"]["engine"], "antigravity");
    assert_eq!(claimed["session"], "");
    assert!(claimed["prompt"].as_str().unwrap().contains("## Task #"));
    let session = claimed["agent_session_id"].as_str().unwrap().to_string();
    assert!(claimed["provider_session_id"].is_null());

    // A second claim loses the race.
    let (status, body) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/agent/tasks/{id}/claim"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // The provider handle is only accepted for the live session and its provider.
    let (status, _) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/agent/tasks/{id}/provider-session"),
        Some(json!({ "agent_session_id": "stale", "provider": "antigravity", "provider_session_id": "h-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/agent/tasks/{id}/provider-session"),
        Some(json!({ "agent_session_id": session, "provider": "claude", "provider_session_id": "h-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/agent/tasks/{id}/provider-session"),
        Some(json!({ "agent_session_id": session, "provider": "antigravity", "provider_session_id": "h-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let handle: Option<String> = sqlx::query("SELECT provider_session_id FROM dcode_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(handle.as_deref(), Some("h-1"));

    // The CLI is frozen while the task runs; an edit at rest drops both sessions.
    let (status, body) = call(app.clone(), "PATCH", base.clone(), Some(json!({ "provider": "claude" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["key"], "dcode::tasks.provider_locked_running");
    let (status, updated) = call(app.clone(), "PATCH", base.clone(), Some(json!({ "title": "Renamed" }))).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(updated["task"]["agent_session_id"].is_null());
    assert!(updated["task"]["provider_session_id"].is_null());
    assert_eq!(updated["task"]["provider"], "antigravity");

    // A fresh answer puts the task back in the queue; an answer to a live run keeps its context.
    sqlx::query("UPDATE dcode_tasks SET status = 'feedback', feedback_context = 'running', feedback_question = 'Lanjut?', agent_session_id = NULL WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/tasks/{id}/answer-feedback"),
        Some(json!({ "answer": "Lanjut" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["task"]["status"], "todo");
    let row = sqlx::query("SELECT status, feedback_question, feedback_answer FROM dcode_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>(0), "todo");
    assert_eq!(row.get::<Option<String>, _>(1), None);
    assert_eq!(row.get::<String, _>(2), "Lanjut");

    sqlx::query("UPDATE dcode_tasks SET status = 'feedback', feedback_context = 'running', feedback_question = 'Lagi?', agent_session_id = 'live' WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dcode/tasks/{id}/answer-feedback"),
        Some(json!({ "answer": "Ya" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["task"]["status"], "running");

    // Retry: configured tasks return to `todo`, unconfigured ones to `backlog`, sessions dropped.
    sqlx::query("UPDATE dcode_tasks SET status = 'cancelled', agent_session_id = 'x', provider_session_id = 'y' WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, retried) = call(app.clone(), "POST", format!("/api/plugins/dcode/tasks/{id}/retry"), None).await;
    assert_eq!(status, StatusCode::OK, "{retried}");
    assert_eq!(retried["task"]["status"], "todo");
    assert!(retried["task"]["agent_session_id"].is_null());
    assert!(retried["task"]["provider_session_id"].is_null());
}

#[tokio::test]
async fn a_worker_heartbeat_says_no_cli_only_when_not_one_provider_runs() {
    let (app, _temp, _manager) = setup_app().await;
    let call = |app: axum::Router, method: &str, uri: &str, body: Option<serde_json::Value>| {
        let request = axum::http::Request::builder().method(method).uri(uri);
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(axum::body::Body::from(body.to_string())),
            None => request.body(axum::body::Body::empty()),
        };
        let request = request.unwrap();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default())
        }
    };

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/agent/heartbeat",
        Some(serde_json::json!({ "providers": { "claude": false, "agy": false, "codex": false } })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["state"], "no_cli");

    let (status, body) = call(app.clone(), "GET", "/api/plugins/dcode/agent/heartbeat", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["state"], "no_cli");
    assert_eq!(body["providers"]["agy"], false);

    let (status, body) = call(
        app,
        "POST",
        "/api/plugins/dcode/agent/heartbeat",
        Some(serde_json::json!({ "providers": { "claude": false, "agy": true, "codex": false } })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["state"], "ready");
}

#[tokio::test]
async fn ai_settings_round_trip_and_validation_through_the_guest() {
    let (app, _temp, _manager) = setup_app().await;
    let call = |app: axum::Router, method: &str, uri: &str, body: Option<serde_json::Value>| {
        let request = axum::http::Request::builder().method(method).uri(uri);
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(axum::body::Body::from(body.to_string())),
            None => request.body(axum::body::Body::empty()),
        };
        let request = request.unwrap();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default())
        }
    };

    let (status, body) = call(app.clone(), "GET", "/api/plugins/dcode/ai", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["settings"]["engine"], "claude");
    assert_eq!(body["settings"]["openai"]["base_url"], "https://api.openai.com/v1");
    assert_eq!(body["settings"]["orchestrator"]["enabled"], false);
    assert_eq!(body["engines"].as_array().map(Vec::len), Some(5));
    assert_eq!(body["engines"][0]["id"], "claude");
    assert_eq!(body["engines"][3]["id"], "opencode");
    assert_eq!(body["engines"][4]["id"], "openai");
    assert_eq!(body["orchestrator"]["available"], false);
    assert!(body["orchestrator"]["reason"].as_str().unwrap().contains("worker"));

    let (status, body) = call(
        app.clone(),
        "PUT",
        "/api/plugins/dcode/ai",
        Some(serde_json::json!({"engine": "gemini"})),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "invalid_engine");

    let (status, body) = call(
        app.clone(),
        "PUT",
        "/api/plugins/dcode/ai",
        Some(serde_json::json!({
            "engine": "codex",
            "openai": {"base_url": " https://api.example.com/v1/ ", "models": ["gpt-5", "gpt-5", ""]},
            "orchestrator": {"enabled": true, "method": "claude", "lead": {"engine": "claude"}, "workers": [{"engine": "claude"}]},
        })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["settings"]["engine"], "codex");
    assert_eq!(body["settings"]["openai"]["base_url"], "https://api.example.com/v1");
    assert_eq!(body["settings"]["openai"]["models"], serde_json::json!(["gpt-5"]));
    assert_eq!(body["settings"]["orchestrator"]["enabled"], true);
    assert_eq!(body["orchestrator"]["available"], false, "the agent runtime is not running in this test");

    let (status, body) = call(app.clone(), "GET", "/api/plugins/dcode/ai", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["settings"]["engine"], "codex", "the update persisted in package KV");
    assert_eq!(body["settings"]["openai"]["base_url"], "https://api.example.com/v1");

    let (status, body) = call(
        app,
        "GET",
        "/api/plugins/dcode/ai/models?engine=openai&source=endpoint",
        None,
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "dcode::ai.models_failed");
}

#[tokio::test]
async fn ai_skills_menu_and_unknown_picks_through_the_guest() {
    let (app, _temp, _manager) = setup_app().await;
    let call = |app: axum::Router, method: &str, uri: &str, body: Option<serde_json::Value>| {
        let request = axum::http::Request::builder().method(method).uri(uri);
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(axum::body::Body::from(body.to_string())),
            None => request.body(axum::body::Body::empty()),
        };
        let request = request.unwrap();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default())
        }
    };

    let (status, body) = call(app.clone(), "GET", "/api/plugins/dcode/ai/skills", None).await;
    assert_eq!(status, 200, "{body}");
    let ids: Vec<&str> = body["skills"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"plan") && ids.contains(&"debug"), "{ids:?}");
    assert!(!ids.contains(&"caveman") && !ids.contains(&"ponytail"), "always-on skills stay out of the menu");
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    for skill in body["skills"].as_array().unwrap() {
        assert!(!skill["description"].as_str().unwrap().is_empty());
    }

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/ai/run",
        Some(serde_json::json!({"skills": [{"id": "nope"}]})),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "dcode::ai.skill_unknown");

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/ai/run",
        Some(serde_json::json!({"skills": [{"id": "caveman"}]})),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "dcode::ai.skill_unknown", "an always-on skill is not a valid pick");

    let (status, body) = call(
        app,
        "POST",
        "/api/plugins/dcode/ai/run",
        Some(serde_json::json!({"skills": (0..11).map(|_| serde_json::json!({"id": "plan"})).collect::<Vec<_>>()})),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "invalid_skills");
}

#[tokio::test]
async fn marking_ready_refuses_text_the_owner_has_not_seen() {
    let (app, _temp, _manager) = setup_app().await;
    let call = |app: axum::Router, method: &str, uri: String, body: Option<serde_json::Value>| {
        let request = axum::http::Request::builder().method(method).uri(uri);
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(axum::body::Body::from(body.to_string())),
            None => request.body(axum::body::Body::empty()),
        };
        let request = request.unwrap();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default())
        }
    };

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/tasks".into(),
        Some(serde_json::json!({"project_id": 1, "title": "Ship it", "description": "one"})),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let id = body["task"]["id"].as_i64().expect("task id");

    let (status, body) = call(
        app.clone(),
        "PATCH",
        format!("/api/plugins/dcode/tasks/{id}"),
        Some(serde_json::json!({"is_configured": true, "expected_title": "Older title", "expected_description": "one"})),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "dcode::tasks.ready_stale");

    let (status, body) = call(
        app,
        "PATCH",
        format!("/api/plugins/dcode/tasks/{id}"),
        Some(serde_json::json!({"is_configured": true, "expected_title": "Ship it", "expected_description": "one"})),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["task"]["is_configured"], true);
}

#[tokio::test]
async fn test_dproject_dp0_local_routes_sqlite() {
    let (app, _temp, _manager) = setup_app().await;

    let call = |app: axum::Router, method: &str, uri: String, body: Option<Value>| {
        let req = Request::builder().method(method).uri(uri);
        let req = match body {
            Some(v) => req.header("content-type", "application/json").body(Body::from(v.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        async move {
            let res = app.oneshot(req).await.unwrap();
            let status = res.status().as_u16();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let val = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
            (status, val)
        }
    };

    // 1. Seed demo project via POST /demo
    let (s, demo) = call(app.clone(), "POST", "/api/plugins/dproject/demo".into(), Some(json!({}))).await;
    assert_eq!(s, 201, "demo={demo}");
    let pid = demo["id"].as_i64().expect("demo project id");

    // Second POST /demo -> 409 conflict
    let (s, _) = call(app.clone(), "POST", "/api/plugins/dproject/demo".into(), Some(json!({}))).await;
    assert_eq!(s, 409);

    // 2. UI state & role-kinds round-trip against dproject_settings SQLite table
    let (s, _) = call(
        app.clone(),
        "PUT",
        "/api/plugins/dproject/ui-state".into(),
        Some(json!({ "state": { "projectId": pid } })),
    )
    .await;
    assert_eq!(s, 200);
    let (s, ui) = call(app.clone(), "GET", "/api/plugins/dproject/ui-state".into(), None).await;
    assert_eq!(s, 200);
    assert_eq!(ui["state"]["projectId"], pid);

    let (s, _) = call(
        app.clone(),
        "PUT",
        "/api/plugins/dproject/role-kinds".into(),
        Some(json!({ "rows": [{ "role": "Engineer", "kind": "code" }] })),
    )
    .await;
    assert_eq!(s, 200);
    let (s, rk) = call(app.clone(), "GET", "/api/plugins/dproject/role-kinds".into(), None).await;
    assert_eq!(s, 200);
    assert_eq!(rk["rows"][0]["kind"], "code");

    // 3. Import outline + distribute weights + reorder + sync pics
    let (s, out) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dproject/projects/{pid}/outline"),
        Some(json!({
            "rows": [
                { "depth": 0, "type": "module", "name": "DP0 Mod A" },
                { "depth": 1, "type": "task", "name": "DP0 Task 100% check" }
            ]
        })),
    )
    .await;
    assert_eq!(s, 201, "outline={out}");
    assert_eq!(out["modules"], 1);
    assert_eq!(out["tasks"], 1);

    let (s, dist) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dproject/projects/{pid}/modules/distribute-weights"),
        Some(json!({})),
    )
    .await;
    assert_eq!(s, 200, "dist={dist}");

    // 4. Create person, log time entry, post comment, search, board order, timeline, workload
    let (s, person) = call(
        app.clone(),
        "POST",
        "/api/plugins/dproject/people".into(),
        Some(json!({ "name": "Budi", "capacity": 4, "capacity_hours": 32 })),
    )
    .await;
    assert_eq!(s, 201, "person={person}");
    let person_id = person["id"].as_i64().unwrap();

    let (s, tasks) = call(app.clone(), "GET", format!("/api/plugins/dproject/projects/{pid}/tasks"), None).await;
    assert_eq!(s, 200);
    let task_id = tasks[0]["id"].as_i64().unwrap();

    let (s, entry) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dproject/tasks/{task_id}/time-entries"),
        Some(json!({ "person_id": person_id, "spent_on": "2026-08-10", "hours": 1.5, "note": "Work" })),
    )
    .await;
    assert_eq!(s, 201, "entry={entry}");
    assert_eq!(entry["entry"]["project_id"], pid);

    let (s, comm) = call(
        app.clone(),
        "POST",
        format!("/api/plugins/dproject/tasks/{task_id}/comments"),
        Some(json!({ "body": "Checking DP0 comment in WASM", "author_id": person_id })),
    )
    .await;
    assert_eq!(s, 201, "comm={comm}");

    let (s, search) = call(app.clone(), "GET", "/api/plugins/dproject/search?q=100%25".into(), None).await;
    assert_eq!(s, 200, "search={search}");
    assert_eq!(search["tasks"]["items"].as_array().unwrap().len(), 1);

    let (s, tl) = call(app.clone(), "GET", format!("/api/plugins/dproject/projects/{pid}/timeline"), None).await;
    assert_eq!(s, 200, "tl={tl}");
    assert!(!tl["entries"].as_array().unwrap().is_empty());

    let (s, wl) = call(app.clone(), "GET", "/api/plugins/dproject/people/workload".into(), None).await;
    assert_eq!(s, 200, "wl={wl}");
    assert!(!wl["weeks"].as_array().unwrap().is_empty());
}

async fn call(
    app: axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-dlabsos-request", "true");
    let body = if let Some(b) = body {
        req = req.header("content-type", "application/json");
        Body::from(b.to_string())
    } else {
        Body::empty()
    };
    let resp = app.oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status().as_u16();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        json!({ "_raw": String::from_utf8_lossy(&bytes).to_string() })
    });
    (status, val)
}

#[tokio::test]
async fn test_dproject_dp1_sharing_doc_sync_and_unjoined_guard_sqlite() {
    let (app, _tmp, manager) = setup_app().await;

    let project_uid = "11111111-1111-4111-8111-111111111111";
    let invite_frame = json!({
        "type": "mailbox",
        "app": "dproject-sync",
        "msg_type": "invite",
        "id": "dp1-invite-test-1",
        "sender": "owner-endpoint-hex",
        "payload": json!({
            "kind": "invite",
            "project_uid": project_uid,
            "project_name": "Shared Roadmap",
            "owner_endpoint": "owner-endpoint-hex",
            "role": "member"
        }).to_string(),
    });
    assert!(
        manager.dispatch_p2p_frame(&invite_frame).await.unwrap() >= 1,
        "DProject must own dproject-sync mailbox"
    );

    // Invitations endpoint lists the pending invite; GET /projects hides unjoined mirrors.
    let (s, inv) = call(app.clone(), "GET", "/api/plugins/dproject/sharing/invitations".into(), None).await;
    assert_eq!(s, 200, "inv={inv}");
    let invitations = inv["invitations"].as_array().expect("invitations");
    assert_eq!(invitations.len(), 1);
    let mirror_id = invitations[0]["project_id"].as_i64().unwrap();
    assert_eq!(invitations[0]["project_uid"], project_uid);
    assert_eq!(invitations[0]["project_name"], "Shared Roadmap");

    let (s, listed) = call(app.clone(), "GET", "/api/plugins/dproject/projects".into(), None).await;
    assert_eq!(s, 200);
    let projects = listed.as_array().unwrap();
    assert!(!projects.iter().any(|p| p["id"] == mirror_id));

    // Unjoined guard blocks mutations with 409 while permitting GET.
    let (s, get_mirror) = call(app.clone(), "GET", &format!("/api/plugins/dproject/projects/{mirror_id}"), None).await;
    assert_eq!(s, 200, "get_mirror={get_mirror}");
    assert_eq!(get_mirror["project"]["syncing"], true);

    let (s, err_mut) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{mirror_id}/modules"),
        Some(json!({ "name": "Blocked" })),
    )
    .await;
    assert_eq!(s, 409, "expected 409 unjoined guard, got {s}: {err_mut}");

    // Accepting while offline fails gracefully with 502 (p2p-unavailable) and leaves it unjoined.
    let (s, err_accept) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{mirror_id}/sharing/respond"),
        Some(json!({ "accept": true })),
    )
    .await;
    assert_eq!(s, 502, "expected 502 when p2p daemon offline, got {s}: {err_accept}");
    assert_eq!(err_accept["key"], "dproject::errors.share_failed");

    // Simulate P2P doc_join completion (membership accepted) in SQLite.
    let dproject_pool = manager
        .get_package("dproject")
        .await
        .unwrap()
        .db_pool
        .clone()
        .unwrap();
    sqlx::query("UPDATE dproject_memberships SET state = 'accepted', responded_at = '2026-12-01T00:00:00Z' WHERE project_id = ?")
        .bind(mirror_id)
        .execute(&dproject_pool)
        .await
        .unwrap();

    let (s, listed_after) = call(app.clone(), "GET", "/api/plugins/dproject/projects".into(), None).await;
    assert_eq!(s, 200);
    assert!(listed_after.as_array().unwrap().iter().any(|p| p["id"] == mirror_id));

    // Verify sharing endpoint state and deliver module + task change frames via p2p.inbound -> fold into SQLite.
    let (s, share_state) = call(
        app.clone(),
        "GET",
        &format!("/api/plugins/dproject/projects/{mirror_id}/sharing"),
        None,
    )
    .await;
    assert_eq!(s, 200, "share_state={share_state}");
    assert_eq!(share_state["uid"], project_uid);
    assert_eq!(share_state["is_mirror"], true);

    // sha256("dproject:11111111-1111-4111-8111-111111111111")
    let topic = "e800dc41f6ac8e28aacf78beb0d25f83346abec53762349666057017f41ed3be";

    let mod_frame = json!({
        "type": "change",
        "topic": topic,
        "key": "module:mod-uid-1",
        "value": json!({
            "uid": "mod-uid-1",
            "name": "Synced Module",
            "status": "todo",
            "sort_order": 1
        }).to_string(),
        "author": "owner-endpoint-hex",
    });
    manager
        .dispatch_event("dproject", "p2p.inbound", &mod_frame.to_string())
        .await
        .expect("deliver module change frame via p2p.inbound");

    let task_frame = json!({
        "type": "change",
        "topic": topic,
        "key": "task:task-uid-1",
        "value": json!({
            "uid": "task-uid-1",
            "module_uid": "mod-uid-1",
            "title": "Synced From Peer",
            "status": "todo",
            "priority": "medium",
            "board_order": 1
        }).to_string(),
        "author": "owner-endpoint-hex",
    });
    manager
        .dispatch_event("dproject", "p2p.inbound", &task_frame.to_string())
        .await
        .expect("deliver task change frame via p2p.inbound");

    let (s, get_after_sync) = call(app.clone(), "GET", &format!("/api/plugins/dproject/projects/{mirror_id}"), None).await;
    assert_eq!(s, 200, "get_after_sync={get_after_sync}");
    assert_eq!(get_after_sync["project"]["syncing"], false);
    assert_eq!(get_after_sync["modules"][0]["name"], "Synced Module");
    assert_eq!(get_after_sync["modules"][0]["created_by"], "");
    assert_eq!(get_after_sync["modules"][0]["updated_by"], "");
    assert_eq!(get_after_sync["modules"][0]["tasks"][0]["title"], "Synced From Peer");
    assert_eq!(get_after_sync["modules"][0]["tasks"][0]["created_by"], "");
    let synced_task_id = get_after_sync["modules"][0]["tasks"][0]["id"].as_i64().unwrap();

    // DP4: peer comment syncs over p2p.inbound with fallback author_name & remote_attachments count, and deletes cleanly.
    let comment_frame = json!({
        "type": "change",
        "topic": topic,
        "key": "comment:c-uid-1",
        "value": json!({
            "target": "task",
            "target_uid": "task-uid-1",
            "author_name": "Raien",
            "body": "Komentar dari peer",
            "attachments": 2,
            "created_by": "owner-endpoint-hex",
            "created_at": "2026-11-29 09:55:00"
        }).to_string(),
        "author": "owner-endpoint-hex",
    });
    manager
        .dispatch_event("dproject", "p2p.inbound", &comment_frame.to_string())
        .await
        .expect("deliver comment change frame");

    let (s, comms) = call(app.clone(), "GET", &format!("/api/plugins/dproject/tasks/{synced_task_id}/comments"), None).await;
    assert_eq!(s, 200, "comms={comms}");
    assert_eq!(comms.as_array().unwrap().len(), 1);
    assert_eq!(comms[0]["body"], "Komentar dari peer");
    assert_eq!(comms[0]["author"]["name"], "Raien");
    assert_eq!(comms[0]["remote_attachments"], 2);

    let del_comment_frame = json!({
        "type": "change",
        "topic": topic,
        "key": "comment:c-uid-1",
        "value": Value::Null,
        "author": "owner-endpoint-hex",
    });
    manager
        .dispatch_event("dproject", "p2p.inbound", &del_comment_frame.to_string())
        .await
        .expect("deliver comment delete frame");

    let (s, comms_after) = call(app.clone(), "GET", &format!("/api/plugins/dproject/tasks/{synced_task_id}/comments"), None).await;
    assert_eq!(s, 200);
    assert_eq!(comms_after.as_array().unwrap().len(), 0);

    // Joined mirror now permits mutations (unjoined 409 guard lifted) and stamps local creator as null.
    let (s, mod_created) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{mirror_id}/modules"),
        Some(json!({ "name": "Allowed After Join" })),
    )
    .await;
    assert_eq!(s, 201, "expected 201 after join, got {s}: {mod_created}");
    assert!(mod_created["created_by"].is_null());
    assert!(mod_created["updated_by"].is_null());

    // Declining a second invite while offline also reports 502 share_failed cleanly.
    let decline_uid = "22222222-2222-4222-8222-222222222222";
    let invite2 = json!({
        "type": "mailbox",
        "app": "dproject-sync",
        "msg_type": "invite",
        "id": "dp1-invite-test-2",
        "sender": "owner-endpoint-hex",
        "payload": json!({
            "kind": "invite",
            "project_uid": decline_uid,
            "project_name": "Declined Roadmap",
            "owner_endpoint": "owner-endpoint-hex",
            "role": "viewer"
        }).to_string(),
    });
    assert!(manager.dispatch_p2p_frame(&invite2).await.unwrap() >= 1);
    let (s, inv2) = call(app.clone(), "GET", "/api/plugins/dproject/sharing/invitations".into(), None).await;
    assert_eq!(s, 200);
    assert_eq!(inv2["invitations"].as_array().unwrap().len(), 1);
    let m2_id = inv2["invitations"][0]["project_id"].as_i64().unwrap();
    let (s, declined) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{m2_id}/sharing/respond"),
        Some(json!({ "accept": false })),
    )
    .await;
    assert_eq!(s, 502, "declined={declined}");
    assert_eq!(declined["key"], "dproject::errors.share_failed");
}

#[tokio::test]
async fn test_dp6_dependencies_mirror_between_dproject_and_dcode_sqlite() {
    let (app, temp, _manager) = setup_app().await;
    let repo = temp.path().join("dp6-repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo_path = repo.to_string_lossy().to_string();

    // 1. Create project linked to repo, module, and 4 tasks (A, B, C, Unpushed)
    let (s, proj) = call(
        app.clone(),
        "POST",
        "/api/plugins/dproject/projects",
        Some(json!({ "name": "DP6 Project", "repo_path": repo_path })),
    )
    .await;
    assert_eq!(s, 201, "create proj={proj}");
    let pid = proj["id"].as_i64().unwrap();

    let (s, module) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{pid}/modules"),
        Some(json!({ "name": "Core" })),
    )
    .await;
    assert_eq!(s, 201);
    let mid = module["id"].as_i64().unwrap();

    let mut dp_ids = Vec::new();
    for title in ["Task A", "Task B", "Task C", "Unpushed"] {
        let (s, t) = call(
            app.clone(),
            "POST",
            &format!("/api/plugins/dproject/modules/{mid}/tasks"),
            Some(json!({ "title": title })),
        )
        .await;
        assert_eq!(s, 201, "create task={t}");
        dp_ids.push(t["id"].as_i64().unwrap());
    }
    let (a_dp, b_dp, c_dp, u_dp) = (dp_ids[0], dp_ids[1], dp_ids[2], dp_ids[3]);

    // 2. Push A, B, C to DCode via push-to-code (verifying uid-based idempotency)
    let mut dc_ids = Vec::new();
    for &dp_id in &[a_dp, b_dp, c_dp] {
        let (s, pushed) = call(
            app.clone(),
            "POST",
            &format!("/api/plugins/dproject/projects/{pid}/tasks/{dp_id}/push-to-code"),
            None,
        )
        .await;
        assert_eq!(s, 200, "push={pushed}");
        assert_eq!(pushed["created"], true);
        dc_ids.push(pushed["id"].as_i64().unwrap());
    }
    let (a_dc, b_dc, c_dc) = (dc_ids[0], dc_ids[1], dc_ids[2]);

    let (s, repushed) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{pid}/tasks/{a_dp}/push-to-code"),
        None,
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(repushed["created"], false);
    assert_eq!(repushed["id"].as_i64(), Some(a_dc));

    // Also create a DCode-local task and link B -> [Local] so we verify DCode-local edges survive DProject removals.
    let (s, open_res) = call(
        app.clone(),
        "POST",
        &format!("/api/plugins/dproject/projects/{pid}/sharing/open-in-code"),
        None,
    )
    .await;
    assert_eq!(s, 200, "open={open_res}");
    let dc_proj_id = open_res["project_id"].as_i64().unwrap();
    let (s, local_dc) = call(
        app.clone(),
        "POST",
        "/api/plugins/dcode/tasks",
        Some(json!({ "project_id": dc_proj_id, "title": "Local Code Task" })),
    )
    .await;
    assert_eq!(s, 201, "local_dc={local_dc}");
    let local_dc_id = local_dc["task"]["id"].as_i64().unwrap();

    let (s, _) = call(
        app.clone(),
        "PUT",
        &format!("/api/plugins/dcode/tasks/{b_dc}/dependencies"),
        Some(json!({ "depends_on": [local_dc_id] })),
    )
    .await;
    assert_eq!(s, 200);

    // 3. DProject adds B -> [A, Unpushed]; DCode should gain A (keeping Local) and skip Unpushed.
    let (s, _) = call(
        app.clone(),
        "PUT",
        &format!("/api/plugins/dproject/tasks/{b_dp}/dependencies"),
        Some(json!({ "ids": [a_dp, u_dp] })),
    )
    .await;
    assert_eq!(s, 200);

    let (s, dc_list) = call(
        app.clone(),
        "GET",
        &format!("/api/plugins/dcode/tasks?project_id={dc_proj_id}"),
        None,
    )
    .await;
    assert_eq!(s, 200);
    let dc_b = dc_list["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"].as_i64() == Some(b_dc))
        .unwrap();
    let mut b_dc_deps: Vec<i64> = dc_b["depends_on"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_i64())
        .collect();
    b_dc_deps.sort();
    let mut expected_dc = vec![a_dc, local_dc_id];
    expected_dc.sort();
    assert_eq!(b_dc_deps, expected_dc);

    // 4. DProject clears B -> []; DCode should remove A but preserve Local.
    let (s, _) = call(
        app.clone(),
        "PUT",
        &format!("/api/plugins/dproject/tasks/{b_dp}/dependencies"),
        Some(json!({ "ids": [] })),
    )
    .await;
    assert_eq!(s, 200);

    let (s, dc_list_after) = call(
        app.clone(),
        "GET",
        &format!("/api/plugins/dcode/tasks?project_id={dc_proj_id}"),
        None,
    )
    .await;
    assert_eq!(s, 200);
    let dc_b_after = dc_list_after["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"].as_i64() == Some(b_dc))
        .unwrap();
    let b_dc_deps_after: Vec<i64> = dc_b_after["depends_on"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_i64())
        .collect();
    assert_eq!(b_dc_deps_after, vec![local_dc_id]);

    // 5. DCode links C -> [B]; DProject C must receive B.
    let (s, _) = call(
        app.clone(),
        "PUT",
        &format!("/api/plugins/dcode/tasks/{c_dc}/dependencies"),
        Some(json!({ "depends_on": [b_dc] })),
    )
    .await;
    assert_eq!(s, 200);

    let (s, dp_list) = call(
        app.clone(),
        "GET",
        &format!("/api/plugins/dproject/projects/{pid}/tasks"),
        None,
    )
    .await;
    assert_eq!(s, 200);
    let dp_c = dp_list
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"].as_i64() == Some(c_dp))
        .unwrap();
    let dp_c_deps: Vec<i64> = dp_c["depends_on"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["id"].as_i64())
        .collect();
    assert_eq!(dp_c_deps, vec![b_dp]);
}
