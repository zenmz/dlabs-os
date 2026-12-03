#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_plugin_host::permissions::{FileAccess, FileScopePermission, PackagePermissions};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const DNOTE_WASM: &[u8] = include_bytes!("../../../plugins/DNote/server/backend.wasm");

async fn setup_dnote_app_full() -> (axum::Router, std::sync::Arc<dlabs_plugin_host::PluginHostManager>, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Setup host engine and plugin manager with isolated packages dir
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

    // Define DNote permissions
    let mut perms = PackagePermissions {
        db: true,
        kv: true,
        bus: true,
        p2p: true,
        ..Default::default()
    };
    perms.mailboxes.insert("dnote-sync".to_string());
    perms.settings.insert("*".to_string());
    perms.files.push(FileScopePermission {
        scope: "data".to_string(),
        access: FileAccess::ReadWrite,
    });

    // Load DNote package component
    manager
        .load_package_with_options(
            "dnote",
            "0.2.0",
            DNOTE_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dnote package");

    // Run migrations into package database
    let pkg_db_path = workspace_root
        .join("packages")
        .join("dnote")
        .join("data.sqlite");
    if let Some(parent) = pkg_db_path.parent() {
        std::fs::create_dir_all(parent).expect("create package dir");
    }

    let m1 = include_str!("../../../plugins/DNote/server/migrations/0001_baseline.sql");
    let m2 = include_str!("../../../plugins/DNote/server/migrations/0002_teamspaces.sql");
    let m3 = include_str!("../../../plugins/DNote/server/migrations/0003_page_teamspace_columns.sql");
    let m4 = include_str!("../../../plugins/DNote/server/migrations/0004_page_ystates.sql");
    let package_opt = manager.get_package("dnote").await;
    if let Some(pkg) = package_opt
        && let Some(pool) = &pkg.db_pool
    {
        for sql in [m1, m2, m3, m4] {
            sqlx::raw_sql(sql)
                .execute(pool)
                .await
                .expect("run dnote migration");
        }
    }

    // Strangler proxy ownership mapping
    let state = dlabs_http::router::AppState::new()
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager.clone());

    let app = dlabs_http::router::create_app(state);
    (app, manager, temp_dir)
}

async fn setup_dnote_app() -> (axum::Router, tempfile::TempDir) {
    let (app, _manager, temp_dir) = setup_dnote_app_full().await;
    (app, temp_dir)
}

#[tokio::test]
async fn test_halaman_baru_masuk_paling_akhir_di_antara_saudaranya() {
    let (app, _temp) = setup_dnote_app().await;

    // 1. Create root page
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "Root" }).to_string()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let root_json: Value = serde_json::from_slice(&body).unwrap();
    let root_id = root_json["page"]["id"].as_i64().unwrap();

    // 2. Create child 1
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "parent_id": root_id }).to_string()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let first_json: Value = serde_json::from_slice(&body).unwrap();
    let first = &first_json["page"];

    // 3. Create child 2
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "parent_id": root_id }).to_string()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let second_json: Value = serde_json::from_slice(&body).unwrap();
    let second = &second_json["page"];

    assert!(second["position"].as_i64().unwrap() > first["position"].as_i64().unwrap());

    // 4. Verify children order in GET /pages/:id
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{root_id}"))
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();

    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let res: Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(res["children"][0]["id"], first["id"]);
    assert_eq!(res["children"][1]["id"], second["id"]);
}

#[tokio::test]
async fn test_isi_disimpan_dan_dicari_termasuk_tanda_persen() {
    let (app, _temp) = setup_dnote_app().await;

    // Create root "Proyek"
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "Proyek" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let root_id: i64 = serde_json::from_slice::<Value>(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Create child "Rapat"
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "title": "Rapat", "parent_id": root_id }).to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let page_id: i64 = serde_json::from_slice::<Value>(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Create another page
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "title": "Lain", "plain_text": "diskon besar" }).to_string(),
        ))
        .unwrap();
    let _ = app.clone().oneshot(req).await.unwrap();

    // Update "Rapat" with content containing 50%
    const DOC: &str = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"diskon 50%"}]}]}"#;
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{page_id}"))
        .method("PUT")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "content": DOC, "plain_text": "diskon 50%" }).to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Search query with %
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages/search?q=50%")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();

    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let search_res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();

    let results = search_res["results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["id"].as_i64().unwrap(), page_id);
    assert_eq!(results[0]["path"].as_str().unwrap(), "Proyek");
    assert!(results[0]["snippet"].as_str().unwrap().contains("diskon 50%"));
}

#[tokio::test]
async fn test_isi_yang_bukan_dokumen_ditolak() {
    let (app, _temp) = setup_dnote_app().await;

    // Create page
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "Test" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let page_id: i64 = serde_json::from_slice::<Value>(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Invalid json
    for invalid in &["bukan json", r#"{"type":"paragraph"}"#] {
        let req = Request::builder()
            .uri(format!("/api/plugins/dnote/pages/{page_id}"))
            .method("PUT")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(json!({ "content": invalid }).to_string()))
            .unwrap();

        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let err: Value = serde_json::from_slice(
            &resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(err["key"], "dnote::errors.invalid_content");
    }
}

#[tokio::test]
async fn test_sampah_membawa_seluruh_subhalaman_dan_pulih_bersama() {
    let (app, _temp) = setup_dnote_app().await;

    // A -> B -> C
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "A" }).to_string()))
        .unwrap();
    let a_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "title": "B", "parent_id": a_id }).to_string(),
        ))
        .unwrap();
    let b_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "title": "C", "parent_id": b_id }).to_string(),
        ))
        .unwrap();
    let c_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Delete A
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{a_id}"))
        .method("DELETE")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let del_res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(del_res["count"].as_i64().unwrap(), 3);

    // GET /pages -> 0
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let list_res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(list_res["pages"].as_array().unwrap().len(), 0);

    // GET /trash -> 1 (A)
    let req = Request::builder()
        .uri("/api/plugins/dnote/trash")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let trash_res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(trash_res["pages"].as_array().unwrap().len(), 1);
    assert_eq!(trash_res["pages"][0]["id"].as_i64().unwrap(), a_id);

    // Updating page in trash returns 409
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{c_id}"))
        .method("PUT")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "x" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // Restore A
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{a_id}/restore"))
        .method("POST")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // GET /pages -> 3
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let list_res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(list_res["pages"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn test_pindah_halaman_mengatur_urutan_dan_menolak_siklus() {
    let (app, _temp) = setup_dnote_app().await;

    // A, B, Child under A
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "A" }).to_string()))
        .unwrap();
    let a_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "B" }).to_string()))
        .unwrap();
    let b_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "title": "Child", "parent_id": a_id }).to_string(),
        ))
        .unwrap();
    let child_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Move B to index 0
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{b_id}/move"))
        .method("PUT")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({ "parent_id": Value::Null, "index": 0 }).to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Try moving A into itself or into Child (cycle) -> 422
    for target in &[a_id, child_id] {
        let req = Request::builder()
            .uri(format!("/api/plugins/dnote/pages/{a_id}/move"))
            .method("PUT")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(json!({ "parent_id": target }).to_string()))
            .unwrap();

        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let err: Value = serde_json::from_slice(
            &resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(err["key"], "dnote::errors.page_cycle");
    }
}

#[tokio::test]
async fn test_gambar_diunggah_sekali_dan_disajikan_dengan_tipe_yang_benar() {
    let (app, _temp) = setup_dnote_app().await;

    let png_bytes = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
        0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78,
        0x9c, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00,
        0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    // Upload PNG
    let req = Request::builder()
        .uri("/api/plugins/dnote/assets")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "image/png")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(png_bytes.to_vec()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let res: Value = serde_json::from_slice(&body).unwrap();
    let url = res["url"].as_str().unwrap().to_string();

    // Upload same image again -> identical URL
    let req = Request::builder()
        .uri("/api/plugins/dnote/assets")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "image/png")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(png_bytes.to_vec()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let res2: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(url, res2["url"].as_str().unwrap());

    // GET /api/plugins/dnote/assets/{name}
    let req = Request::builder()
        .uri(&url)
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("content-type").unwrap(), "image/png");

    // Invalid path traversal / bad name -> 404
    let req = Request::builder()
        .uri("/api/plugins/dnote/assets/..%2F..%2F.env")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // SVG rejected -> 422
    let req = Request::builder()
        .uri("/api/plugins/dnote/assets")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "image/svg+xml")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from("<svg></svg>"))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn test_subhalaman_yang_dipulihkan_sendiri_naik_ke_atas_kalau_induknya_masih_di_sampah() {
    let (app, _temp) = setup_dnote_app().await;

    // Create A
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "A" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let a_id: i64 = serde_json::from_slice::<Value>(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Create B under A
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "B", "parent_id": a_id }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let b_id: i64 = serde_json::from_slice::<Value>(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    // Delete B first
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{b_id}"))
        .method("DELETE")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let _ = app.clone().oneshot(req).await.unwrap();

    // Sleep slightly to guarantee distinct timestamp
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // Delete A second
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{a_id}"))
        .method("DELETE")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let _ = app.clone().oneshot(req).await.unwrap();

    // Restore B
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{b_id}/restore"))
        .method("POST")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let restored: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();

    // B now lands at top level (parent_id is null)
    assert!(restored["page"]["parent_id"].is_null());

    // A is still in trash
    let req = Request::builder()
        .uri("/api/plugins/dnote/trash")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let trash: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    let trashed_pages = trash["pages"].as_array().unwrap();
    assert!(trashed_pages.iter().any(|p| p["id"].as_i64().unwrap() == a_id));
}

#[tokio::test]
async fn test_hapus_dari_sampah_menghapus_subtree_permanen() {
    let (app, _temp) = setup_dnote_app().await;

    // Create A and B
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "A" }).to_string()))
        .unwrap();
    let a_id: i64 = serde_json::from_slice::<Value>(
        &app.clone()
            .oneshot(req)
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap()["page"]["id"]
        .as_i64()
        .unwrap();

    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "title": "B", "parent_id": a_id }).to_string()))
        .unwrap();
    let _ = app.clone().oneshot(req).await.unwrap();

    // 1st DELETE: soft delete subtree
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{a_id}"))
        .method("DELETE")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert!(!res["permanent"].as_bool().unwrap());

    // 2nd DELETE: permanent delete subtree
    let req = Request::builder()
        .uri(format!("/api/plugins/dnote/pages/{a_id}"))
        .method("DELETE")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let res: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert!(res["permanent"].as_bool().unwrap());
    assert_eq!(res["count"].as_i64().unwrap(), 2);

    // Verify trash is completely empty
    let req = Request::builder()
        .uri("/api/plugins/dnote/trash")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let trash: Value = serde_json::from_slice(
        &resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(trash["pages"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn test_dn1_teamspace_and_contacts_routes_sqlite() {
    let (app, _temp) = setup_dnote_app().await;

    // GET /teamspaces returns empty lists cleanly
    let req = Request::builder()
        .uri("/api/plugins/dnote/teamspaces")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["teamspaces"], json!([]));
    assert_eq!(body["invitations"], json!([]));

    // GET /contacts returns empty list when no P2P node is running
    let req = Request::builder()
        .uri("/api/plugins/dnote/contacts")
        .method("GET")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let contacts: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(contacts["contacts"], json!([]));

    // POST /teamspaces fails with 503 dnote::errors.p2p_unavailable when no P2P node runs
    let req = Request::builder()
        .uri("/api/plugins/dnote/teamspaces")
        .method("POST")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "name": "Offline Teamspace" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let err: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(err["key"], "dnote::errors.p2p_unavailable");

    // Verify GET /pages includes new uid/teamspace_id/updated_by_name fields on newly created page
    let req = Request::builder()
        .uri("/api/plugins/dnote/pages")
        .method("POST")
        .header("host", "localhost")
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "title": "Page With UID" }).to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(created["page"]["uid"].as_str().is_some_and(|s| s.len() == 26));
    assert!(created["page"]["teamspace_id"].is_null());
    assert!(created["page"]["updated_by_name"].is_null());
}

#[tokio::test]
async fn test_dn3_pinned_blobs_extension_sqlite() {
    let (_app, manager, _temp) = setup_dnote_app_full().await;

    let pkg = manager.get_package("dnote").await.expect("loaded dnote");
    let pool = pkg.db_pool.as_ref().expect("dnote db pool");
    let blob_id = "a".repeat(64);
    let content = json!({
        "type": "doc",
        "content": [{
            "type": "image",
            "attrs": { "src": format!("/api/plugins/dnote/assets/{blob_id}.png") }
        }]
    })
    .to_string();

    sqlx::query("INSERT INTO dnote_teamspaces (uid, name, creator_endpoint) VALUES ('01JTS000000000000000000001', 'Tim', 'ep-owner')")
        .execute(pool)
        .await
        .expect("insert teamspace");
    sqlx::query("INSERT INTO dnote_pages (uid, teamspace_id, title, content, plain_text, position) VALUES ('01JPG000000000000000000001', 1, 'Img Page', ?, '', 1)")
        .bind(&content)
        .execute(pool)
        .await
        .expect("insert teamspace page");

    let pins_raw = manager
        .dispatch_extension("dnote", "pinned-blobs", "list", "{}")
        .await
        .expect("dnote pinned-blobs.list extension");
    let pins_val: Value = serde_json::from_str(&pins_raw).unwrap();
    assert_eq!(pins_val["blobs"], json!([blob_id]));
}

#[tokio::test]
async fn test_dn2_ystates_sqlite_and_private_refusal() {
    let (app, manager, _temp) = setup_dnote_app_full().await;

    // 1. Private page rejects ystate with 422 dnote::errors.ystate_private
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dnote/pages")
                .method("POST")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "title": "Private Page" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let priv_created: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let priv_id = priv_created["page"]["id"].as_i64().unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/plugins/dnote/pages/{priv_id}"))
                .method("PUT")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "ystate": "AQID" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let err: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(err["key"], "dnote::errors.ystate_private");

    // 2. Teamspace page returns sorted ystates array from dnote_page_ystates table
    let pkg = manager.get_package("dnote").await.expect("loaded dnote");
    let pool = pkg.db_pool.as_ref().expect("dnote db pool");
    let ep_a = "a".repeat(64);
    let ep_b = "b".repeat(64);
    sqlx::query("INSERT INTO dnote_teamspaces (uid, name, creator_endpoint) VALUES ('01JTS000000000000000000002', 'Collab', ?)")
        .bind(&ep_a)
        .execute(pool)
        .await
        .expect("insert teamspace");
    sqlx::query("INSERT INTO dnote_pages (uid, teamspace_id, title, content, plain_text, position) VALUES ('01JPG000000000000000000002', 1, 'Collab Page', '{\"type\":\"doc\",\"content\":[]}', '', 1)")
        .execute(pool)
        .await
        .expect("insert teamspace page");
    sqlx::query("INSERT INTO dnote_page_ystates (page_uid, endpoint_id, state) VALUES ('01JPG000000000000000000002', ?, 'AQID'), ('01JPG000000000000000000002', ?, 'BAUG')")
        .bind(&ep_a)
        .bind(&ep_b)
        .execute(pool)
        .await
        .expect("insert ystates");

    // Teamspace page id = 2 (after priv_id = 1)
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dnote/pages/2")
                .method("GET")
                .header("host", "localhost")
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let shown: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        shown["page"]["ystates"],
        json!([
            { "endpoint_id": ep_a, "state": "AQID" },
            { "endpoint_id": ep_b, "state": "BAUG" },
        ])
    );
}
