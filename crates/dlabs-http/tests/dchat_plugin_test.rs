#![allow(clippy::unwrap_used, clippy::expect_used)]

//! DChat WASM backend wired through the real host: inbound mailbox frames, HTTP decisions and the install job.

use std::collections::HashSet;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DCHAT_WASM: &[u8] = include_bytes!("../../../plugins/DChat/server/backend.wasm");
const PEER: &str = "d5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c";

async fn setup() -> (axum::Router, Arc<PluginHostManager>, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    std::fs::create_dir_all(root.join("plugins/DChat")).unwrap();
    std::fs::write(root.join("plugins/DChat/manifest.json"), include_str!("../../../plugins/DChat/manifest.json")).unwrap();

    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: root.join("packages"),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        Arc::new(HostEngine::new().unwrap()),
        Arc::new(CompileCache::new(root.join("cache"))),
        Arc::new(services),
    ));
    let permissions = PackagePermissions {
        db: true,
        p2p: true,
        bus: true,
        manage_packages: true,
        mailboxes: HashSet::from(["dchat".to_string(), "dnode".to_string()]),
        files: vec![FileScopePermission { scope: "data".into(), access: FileAccess::ReadWrite }],
        ..Default::default()
    };
    let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/DChat/server/migrations");
    manager
        .load_package_with_options("dchat", "2.2.0", DCHAT_WASM, Some(PackageLimits::default()), Some(permissions), Some(&migrations))
        .await
        .expect("load dchat");

    let state = dlabs_http::router::AppState::new()
        .with_workspace_root(root)
        .with_plugin_manager(manager.clone());
    dlabs_http::package_admin::attach(&state).await;
    (dlabs_http::router::create_app(state), manager, temp)
}

async fn call(app: &axum::Router, method: &str, uri: &str) -> (StatusCode, Value) {
    let req = Request::builder()
        .uri(uri)
        .method(method)
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn frame(app: &str, msg_type: &str, body: Value) -> Value {
    json!({ "type": "mailbox", "app": app, "msg_type": msg_type, "id": format!("{msg_type}:x"), "payload": body.to_string(), "sender": PEER })
}

#[tokio::test]
async fn inbound_offer_is_decided_locally_and_install_job_fails_closed_without_bytes() {
    let (app, manager, _temp) = setup().await;

    let offer = json!({ "job_id": "JOB-1", "slug": "dkit", "type": "plugin", "name": "DKit", "version": "1.0.0", "sha256": "ab".repeat(32), "size": 2048 });
    assert_eq!(manager.dispatch_p2p_frame(&frame("dchat", "install-request", offer)).await, Ok(1));

    let (status, list) = call(&app, "GET", "/api/plugins/dchat/jobs?direction=inbound").await;
    assert_eq!(status, StatusCode::OK);
    let job = &list["jobs"][0];
    assert_eq!((job["job_id"].as_str(), job["state"].as_str(), job["size"].as_i64()), (Some("JOB-1"), Some("offered"), Some(2048)));
    assert!(job["offer_expires_at"].as_str().is_some_and(|t| t.ends_with("+00:00")));

    // The decision is recorded, but the reply cannot leave without a P2P node.
    let (status, body) = call(&app, "POST", "/api/plugins/dchat/jobs/JOB-1/accept").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["key"], "dchat::errors.decide_failed");
    let (_, body) = call(&app, "GET", "/api/plugins/dchat/jobs/JOB-1").await;
    assert_eq!(body["job"]["state"], "accepted");

    assert_eq!(manager.dispatch_p2p_frame(&frame("dchat", "install-ready", json!({ "job_id": "JOB-1" }))).await, Ok(1));

    // The sender is unreachable, so the pull fails and the transfer is marked failed (retries see it settled).
    let run = manager.dispatch_job("dchat", "install-pushed-package", &json!({ "job_id": "JOB-1" }).to_string()).await;
    assert!(run.is_err());
    let (_, body) = call(&app, "GET", "/api/plugins/dchat/jobs/JOB-1").await;
    assert_eq!(body["job"]["state"], "failed");
    assert!(manager.dispatch_job("dchat", "install-pushed-package", &json!({ "job_id": "JOB-1" }).to_string()).await.is_ok());
}

#[tokio::test]
async fn group_copies_legacy_frames_and_bad_requests_are_handled() {
    let (app, manager, _temp) = setup().await;

    let gmsg = json!({ "topic": "1".repeat(64), "author": PEER, "ts": 1, "text": "x" });
    assert_eq!(manager.dispatch_p2p_frame(&frame("dchat", "gmsg", gmsg)).await, Ok(1));
    assert_eq!(manager.dispatch_p2p_frame(&frame("dnode", "install-request", json!({ "job_id": "OLD" }))).await, Ok(1));
    let (_, list) = call(&app, "GET", "/api/plugins/dchat/jobs").await;
    assert_eq!(list["jobs"], json!([]));

    let (status, _) = call(&app, "DELETE", "/api/plugins/dchat/groups/not-hex").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(&app, "POST", "/api/plugins/dchat/jobs/NOPE/decline").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["key"], "dchat::errors.job_not_found");
}
