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
    // The returned-scan pipeline seals at rest through the host encrypter, exactly like the real node.
    let encrypter = dlabs_crypt::Encrypter::from_env("base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=", None)
        .expect("test app key");
    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: workspace_root.join("packages"),
        encrypter: Some(Arc::new(encrypter)),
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
        p2p: true,
        ..Default::default()
    };
    perms.settings.insert("*".to_string());
    perms.secrets.insert("encrypt".to_string());
    perms.secrets.insert("decrypt".to_string());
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

#[tokio::test]
async fn templates_bundles_and_returned_scans_are_real_artifacts() {
    use sqlx::Row;

    let (app, _temp, manager) = setup_app().await;
    let post = |app: axum::Router, uri: String, body: Option<Value>| async move {
        let mut request = Request::builder().method("POST").uri(uri);
        let body = match body {
            Some(value) => {
                request = request.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let resp = app.oneshot(request.body(body).unwrap()).await.unwrap();
        let status = resp.status();
        let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        (status, body)
    };
    let get = |app: axum::Router, uri: String| async move {
        let resp = app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, headers, bytes)
    };

    let (status, body) = post(
        app.clone(),
        "/api/plugins/dspec/projects".into(),
        Some(json!({ "name": "Templates Project", "creator": "steward-zen", "repo_fingerprint": "fp-tpl" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let project = body["project"]["project_uid"].as_str().unwrap().to_string();

    // The catalog lists the four industry packages, with their real document counts.
    let (status, _, bytes) = get(app.clone(), "/api/plugins/dspec/templates".into()).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let templates = body["templates"].as_array().unwrap();
    assert_eq!(templates.len(), 4, "{body}");
    let egov = templates.iter().find(|t| t["id"] == "egov").expect("egov");
    assert_eq!(egov["docs_count"], 4);

    // Applying a template creates every document, filled for the chosen system.
    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/templates/apply"),
        Some(json!({ "template_id": "egov", "system_name": "Sipintar" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created_count"], 4, "{body}");
    let documents = body["documents"].as_array().unwrap();
    assert!(documents.iter().all(|doc| doc["title"].as_str().unwrap().contains("Sipintar") || !doc["title"].as_str().unwrap().contains("Sistem")));
    let first = documents[0]["entity_id"].as_str().unwrap().to_string();
    let second = documents[1]["entity_id"].as_str().unwrap().to_string();
    let (status, _, bytes) = get(app.clone(), format!("/api/plugins/dspec/projects/{project}/docs/{first}")).await;
    assert_eq!(status, StatusCode::OK);
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    let content = doc["revision"]["content_inline"].as_str().unwrap_or_default();
    assert!(content.contains("Latar Belakang"), "{content}");
    assert!(content.contains("Sipintar"), "{content}");

    // Signing covers real versions: the preview computes the hash, and a signature is only taken for those bytes.
    let pool = manager.get_package("dspec").await.unwrap().db_pool.clone().unwrap();
    for entity in [&first, &second] {
        sqlx::query("UPDATE dspec_entities SET status = 'review', materialized_rev = current_rev WHERE project_uid = ? AND entity_id = ?")
            .bind(&project)
            .bind(entity)
            .execute(&pool)
            .await
            .unwrap();
    }
    let (status, _, bytes) = get(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/sign-preview?docs={first},{second}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let preview: Value = serde_json::from_slice(&bytes).unwrap();
    let bundle_hash = preview["bundle_hash"].as_str().expect("bundle hash").to_string();
    assert_eq!(bundle_hash.len(), 64);
    let items = preview["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|item| item["blocked"].is_null()));
    assert!(items.iter().all(|item| item["content_sha256"].as_str().unwrap().len() == 64));

    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/signatures"),
        Some(json!({ "signer": "steward-zen", "intent": "approve", "items": items, "bundle_hash": bundle_hash })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["item_count"], 2);
    let stored: i64 = sqlx::query("SELECT COUNT(*) FROM dspec_bundle_items WHERE project_uid = ? AND bundle_hash = ?")
        .bind(&project)
        .bind(&bundle_hash)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, 2);

    // A supplied hash that does not match the items is refused; so is a changed document.
    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/signatures"),
        Some(json!({ "signer": "steward-zen", "intent": "approve", "items": items, "bundle_hash": "00".repeat(32) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let mut tampered = items.clone();
    tampered[0]["content_sha256"] = json!("11".repeat(32));
    let (status, body) = post(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/signatures"),
        Some(json!({ "signer": "steward-zen", "intent": "approve", "items": tampered })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // A signed scan is sealed at rest, served under its sha256, and referenced by a manual signature.
    let png: Vec<u8> = {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&[0u8; 24]);
        bytes
    };
    let boundary = "----dspec-returned";
    let mut form = Vec::new();
    form.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.png\"\r\nContent-Type: image/png\r\n\r\n").as_bytes());
    form.extend_from_slice(&png);
    form.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dspec/projects/{project}/returned-files"))
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(form))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["mime"], "image/png");
    let sha = body["returned_sha256"].as_str().unwrap().to_string();

    let (status, headers, bytes) = get(
        app.clone(),
        format!("/api/plugins/dspec/projects/{project}/returned-files/{sha}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(), "image/png");
    assert_eq!(bytes.to_vec(), png, "the served bytes must be identical");

    // A PDF-looking upload is accepted; anything else is refused by the sniffer.
    let mut bogus = Vec::new();
    bogus.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x.txt\"\r\nContent-Type: text/plain\r\n\r\n").as_bytes());
    bogus.extend_from_slice(b"just text");
    bogus.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/plugins/dspec/projects/{project}/returned-files"))
                .header("x-dlabsos-request", "true")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(bogus))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn test_ds1_member_display_name_from_settings_store() {
    let (app, _temp_dir, manager) = setup_app().await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/plugins/dspec/projects")
                .header("content-type", "application/json")
                .header("x-dlabsos-request", "true")
                .body(Body::from(
                    json!({
                        "name": "DS1 Project",
                        "creator": "ep-self-1",
                        "repo_fingerprint": "fp-ds1"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let created: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let project_uid = created["project"]["project_uid"].as_str().unwrap().to_string();

    for (member, role) in [("ep-self-1", "steward"), ("peer-002", "editor")] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/plugins/dspec/projects/{project_uid}/members"))
                    .header("content-type", "application/json")
                    .header("x-dlabsos-request", "true")
                    .body(Body::from(json!({ "member": member, "role": role }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    manager
        .services()
        .settings
        .write()
        .await
        .insert("user_display_name".into(), "\"Dhuta\"".into());

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/plugins/dspec/projects/{project_uid}/members"))
                .header("x-dlabsos-request", "true")
                .header("x-dspec-actor", "ep-self-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["contacts_available"], json!(false));
    let me = body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["endpoint"] == "ep-self-1")
        .unwrap();
    assert_eq!(me["is_self"], json!(true));
    assert_eq!(me["local_name"], json!("Dhuta"));
    assert_eq!(me["name"], json!("Dhuta"));

    manager
        .services()
        .settings
        .write()
        .await
        .remove("user_display_name");
    let resp2 = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/plugins/dspec/projects/{project_uid}/members"))
                .header("x-dlabsos-request", "true")
                .header("x-dspec-actor", "ep-self-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp2.status(), StatusCode::OK);
    let body2: Value =
        serde_json::from_slice(&resp2.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let me2 = body2["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["endpoint"] == "ep-self-1")
        .unwrap();
    assert!(me2["name"].is_null());
}
