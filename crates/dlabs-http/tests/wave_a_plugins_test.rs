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

const DCODESERVER_WASM: &[u8] =
    include_bytes!("../../../plugins/DCodeServer/server/backend.wasm");
const DSYSTEM_WASM: &[u8] = include_bytes!("../../../plugins/DSystem/server/backend.wasm");
const DCALENDAR_WASM: &[u8] =
    include_bytes!("../../../plugins/DCalendar/server/backend.wasm");
const DCHAT_WASM: &[u8] = include_bytes!("../../../plugins/DChat/server/backend.wasm");

async fn setup_wave_a_app() -> (axum::Router, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Create directories
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DNote"));
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DContainer"));
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DCodeServer"));
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DSystem"));
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DCalendar/database/migrations"));
    let _ = std::fs::create_dir_all(workspace_root.join("plugins/DChat/database/migrations"));
    let _ = std::fs::create_dir_all(workspace_root.join("widgets/Greeting"));
    let _ = std::fs::create_dir_all(workspace_root.join("widgets/Metrics"));
    let _ = std::fs::create_dir_all(workspace_root.join("widgets/DCalendar"));

    // Write sample manifests so dsystem items scanner picks them up
    std::fs::write(
        workspace_root.join("plugins/DCodeServer/manifest.json"),
        include_str!("../../../plugins/DCodeServer/manifest.json"),
    )
    .expect("write dcodeserver manifest");

    std::fs::write(
        workspace_root.join("plugins/DSystem/manifest.json"),
        include_str!("../../../plugins/DSystem/manifest.json"),
    )
    .expect("write dsystem manifest");

    std::fs::write(
        workspace_root.join("plugins/DCalendar/manifest.json"),
        include_str!("../../../plugins/DCalendar/manifest.json"),
    )
    .expect("write dcalendar manifest");

    std::fs::write(
        workspace_root.join("plugins/DChat/manifest.json"),
        include_str!("../../../plugins/DChat/manifest.json"),
    )
    .expect("write dchat manifest");

    std::fs::write(
        workspace_root.join("widgets/Greeting/manifest.json"),
        include_str!("../../../widgets/Greeting/manifest.json"),
    )
    .expect("write greeting manifest");

    std::fs::write(
        workspace_root.join("widgets/Metrics/manifest.json"),
        include_str!("../../../widgets/Metrics/manifest.json"),
    )
    .expect("write metrics manifest");

    std::fs::write(
        workspace_root.join("widgets/DCalendar/manifest.json"),
        include_str!("../../../widgets/DCalendar/manifest.json"),
    )
    .expect("write dcalendar widget manifest");

    // Setup host engine and plugin manager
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

    // 1. Load DCodeServer
    let mut dcs_perms = PackagePermissions {
        db: true,
        ..Default::default()
    };
    dcs_perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    dcs_perms.files.push(FileScopePermission {
        scope: "storage".to_string(),
        access: FileAccess::Read,
    });
    manager
        .load_package_with_options(
            "dcode-server",
            "0.1.0",
            DCODESERVER_WASM,
            Some(PackageLimits::default()),
            Some(dcs_perms),
            None,
        )
        .await
        .expect("load dcode-server package");

    // 2. Load DSystem
    let dsys_perms = PackagePermissions {
        db: true,
        ..Default::default()
    };
    manager
        .load_package_with_options(
            "dsystem",
            "1.0.0",
            DSYSTEM_WASM,
            Some(PackageLimits::default()),
            Some(dsys_perms),
            None,
        )
        .await
        .expect("load dsystem package");

    // 3. Load DCalendar & run baseline migration
    let mut dcal_perms = PackagePermissions {
        db: true,
        ..Default::default()
    };
    dcal_perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    manager
        .load_package_with_options(
            "dcalendar",
            "1.0.0",
            DCALENDAR_WASM,
            Some(PackageLimits::default()),
            Some(dcal_perms),
            None,
        )
        .await
        .expect("load dcalendar package");

    let cal_baseline =
        include_str!("../../../plugins/DCalendar/server/migrations/0001_baseline.sql");
    if let Some(pkg) = manager.get_package("dcalendar").await
        && let Some(pool) = &pkg.db_pool
    {
        sqlx::raw_sql(cal_baseline)
            .execute(pool)
            .await
            .expect("run dcalendar baseline migration");
    }

    // 4. Load DChat & run baseline migration
    let mut dchat_perms = PackagePermissions {
        db: true,
        p2p: true,
        ..Default::default()
    };
    dchat_perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });
    manager
        .load_package_with_options(
            "dchat",
            "2.2.0",
            DCHAT_WASM,
            Some(PackageLimits::default()),
            Some(dchat_perms),
            None,
        )
        .await
        .expect("load dchat package");

    let chat_baseline =
        include_str!("../../../plugins/DChat/server/migrations/0001_baseline.sql");
    if let Some(pkg) = manager.get_package("dchat").await
        && let Some(pool) = &pkg.db_pool
    {
        sqlx::raw_sql(chat_baseline)
            .execute(pool)
            .await
            .expect("run dchat baseline migration");
    }

    // Strangler proxy ownership mapping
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

fn test_req(method: &str, uri: impl AsRef<str>) -> axum::http::request::Builder {
    Request::builder()
        .uri(uri.as_ref())
        .method(method)
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
}

// =========================================================================
// 1. DCODESERVER TESTS
// =========================================================================

#[tokio::test]
async fn test_dcodeserver_session_and_folders() {
    let (app, _temp) = setup_wave_a_app().await;

    // GET /api/plugins/dcode-server/session
    let req = test_req("GET", "/api/plugins/dcode-server/session")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["port"], 3050);
    assert!(val.get("installed").is_some());
    assert!(val.get("running").is_some());

    // GET /api/plugins/dcode-server/folders
    let req = test_req("GET", "/api/plugins/dcode-server/folders")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val.get("projects").is_some());

    // GET /api/plugins/dcode-server/browse?path=/nonexistent_directory_test_123
    let req = test_req(
        "GET",
        "/api/plugins/dcode-server/browse?path=%2Fnonexistent_directory_test_123",
    )
    .body(Body::empty())
    .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

// =========================================================================
// 2. DSYSTEM TESTS
// =========================================================================

#[tokio::test]
async fn test_dsystem_inventory_and_mcp_routes() {
    let (app, _temp) = setup_wave_a_app().await;

    // GET /api/plugins/dsystem/items
    let req = test_req("GET", "/api/plugins/dsystem/items")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["self"], "dsystem");
    assert!(val["plugins"].is_array());
    assert!(val["widgets"].is_array());

    // GET /api/plugins/dsystem/rebuild/status
    let req = test_req("GET", "/api/plugins/dsystem/rebuild/status")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["state"], "idle");

    // GET /api/plugins/dsystem/updates
    let req = test_req("GET", "/api/plugins/dsystem/updates")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["repos"].is_array());
    assert_eq!(val["auto"], false);

    // PUT /api/plugins/dsystem/updates/settings
    let req = test_req("PUT", "/api/plugins/dsystem/updates/settings")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"auto":true}"#))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["auto"], true);

    // POST /api/plugins/dsystem/updates/apply
    let req = test_req("POST", "/api/plugins/dsystem/updates/apply")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["ok"], true);

    // GET /api/plugins/dsystem/mcp
    let req = test_req("GET", "/api/plugins/dsystem/mcp")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["globalEnabled"], true);
    assert!(val["tools"].is_array());
}

// =========================================================================
// 3. DCALENDAR TESTS
// =========================================================================

#[tokio::test]
async fn test_dcalendar_events_recurrence_and_reminders() {
    let (app, _temp) = setup_wave_a_app().await;

    // 1. Create a non-recurring event
    let req = test_req("POST", "/api/plugins/dcalendar/events")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "title": "Strategy Meeting",
                "notes": "Discuss quarterly targets",
                "location": "Boardroom",
                "all_day": false,
                "starts_at": "2026-11-25T09:00:00Z",
                "ends_at": "2026-11-25T10:00:00Z",
                "tzid": "UTC",
                "reminders": [15]
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let event_id = val["event"]["id"].as_i64().unwrap();

    // 2. Query occurrences
    let req = test_req(
        "GET",
        "/api/plugins/dcalendar/events?from=2026-11-24T00:00:00Z&to=2026-11-26T00:00:00Z",
    )
    .body(Body::empty())
    .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let occurrences = val["occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0]["title"], "Strategy Meeting");

    // 3. Create weekly recurring event (MO, WE, FR)
    let req = test_req("POST", "/api/plugins/dcalendar/events")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "title": "Daily Standup",
                "all_day": false,
                "starts_at": "2026-11-16T09:00:00Z",
                "ends_at": "2026-11-16T09:30:00Z",
                "tzid": "UTC",
                "rrule": "FREQ=WEEKLY;BYDAY=MO,WE,FR"
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // 4. Query weekly recurrence range
    let req = test_req(
        "GET",
        "/api/plugins/dcalendar/events?from=2026-11-15T00:00:00Z&to=2026-11-22T00:00:00Z",
    )
    .body(Body::empty())
    .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let occurrences = val["occurrences"].as_array().unwrap();
    let standup_occs: Vec<&Value> = occurrences
        .iter()
        .filter(|o| o["title"] == "Daily Standup")
        .collect();
    assert_eq!(standup_occs.len(), 3);

    // 5. Update event
    let req = test_req("PUT", format!("/api/plugins/dcalendar/events/{event_id}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "title": "Strategy Meeting - Updated",
                "scope": "all"
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 6. Preferences
    let req = test_req("GET", "/api/plugins/dcalendar/preferences")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["preferences"].is_object());

    // 7. Delete event
    let req = test_req(
        "DELETE",
        format!("/api/plugins/dcalendar/events/{event_id}"),
    )
    .body(Body::empty())
    .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

// =========================================================================
// 4. DCHAT TESTS
// =========================================================================

#[tokio::test]
async fn test_dchat_self_auto_senders_groups_and_offers() {
    let (app, _temp) = setup_wave_a_app().await;

    // 1. GET /api/plugins/dchat/self
    let req = test_req("GET", "/api/plugins/dchat/self")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["capabilities"]["kernel_version"], "1.5.0");

    // 2. Auto senders CRUD
    let test_ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let req = test_req("POST", "/api/plugins/dchat/auto-senders")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "endpoint_id": test_ep,
                "label": "Test Node"
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // List auto senders
    let req = test_req("GET", "/api/plugins/dchat/auto-senders")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let senders = val["senders"].as_array().unwrap();
    assert_eq!(senders.len(), 1);
    assert_eq!(senders[0]["endpoint_id"], test_ep);
    assert_eq!(senders[0]["label"], "Test Node");

    // Revoke auto sender
    let req = test_req("DELETE", format!("/api/plugins/dchat/auto-senders/{test_ep}"))
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 3. Groups CRUD
    let topic = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    let req = test_req("PUT", format!("/api/plugins/dchat/groups/{topic}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "id": "grp-1",
                "title": "Rust Core Devs",
                "members": [test_ep],
                "admins": [],
                "keys": [
                    { "hex": test_ep, "epoch": 0 }
                ],
                "createdAt": 1000,
                "updatedAt": 2000
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["group"]["title"], "Rust Core Devs");

    // 4. Package offers and jobs
    let req = test_req("GET", "/api/plugins/dchat/packages")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Offer package
    let req = test_req("POST", "/api/plugins/dchat/offers")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "endpoint_id": test_ep,
                "type": "plugin",
                "slug": "dnote"
            })
            .to_string(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let job_id = val["job_id"].as_str().unwrap();

    // Show job
    let req = test_req("GET", format!("/api/plugins/dchat/jobs/{job_id}"))
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["job"]["state"], "offered");

    // Accept job
    let req = test_req("POST", format!("/api/plugins/dchat/jobs/{job_id}/accept"))
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["job"]["state"], "accepted");
}

