#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::http::StatusCode;
use dlabs_http::shell::{BootPayload, render_shell_html, render_vite_tags};
use dlabs_http::static_files::serve_static_file;
use std::path::PathBuf;

#[test]
fn test_render_shell_html_matches_blade_template() {
    let boot = BootPayload {
        onboarded: true,
        feature_tour_seen: false,
        lock_enabled: false,
        idle_minutes: 0,
        pin_length: 6,
        display_name: "zen".to_string(),
        locale: "en".to_string(),
        reverb: None,
    };

    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let html = render_shell_html(&workspace_root, &boot, "http://127.0.0.1:8000");

    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("<html lang=\"en\">"));
    assert!(html.contains("<title>DLabsOS</title>"));
    assert!(html.contains("<link rel=\"icon\" href=\"/favicon.ico?v=2026071901\" sizes=\"48x48\" type=\"image/x-icon\">"));
    assert!(html.contains("<body class=\"desktop-body\">"));
    assert!(html.contains(r#"<script>window.__DLABS_BOOT__ = {"onboarded":true,"featureTourSeen":false,"lockEnabled":false,"idleMinutes":0,"pinLength":6,"displayName":"zen","locale":"en","reverb":null};</script>"#));
    assert!(html.contains("<div id=\"desktop\"></div>"));
}

#[test]
fn test_render_vite_tags_with_hot_and_manifest() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let tags = render_vite_tags(&workspace_root, "http://127.0.0.1:8000");
    assert!(!tags.is_empty());
    assert!(tags.contains("resources/css/app.css") || tags.contains("/build/assets/app-"));
}

#[tokio::test]
async fn test_static_file_serving_and_traversal_prevention() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let build_dir = workspace_root.join("public/build");

    // 1. Existing manifest file
    let resp = serve_static_file(&build_dir, "manifest.json", false).await;
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. Traversal attempt rejected
    let resp_traversal = serve_static_file(&build_dir, "../../../Cargo.toml", false).await;
    assert_eq!(resp_traversal.status(), StatusCode::NOT_FOUND);

    // 3. Non-existent file returns 404
    let resp_404 = serve_static_file(&build_dir, "non-existent-asset.xyz", false).await;
    assert_eq!(resp_404.status(), StatusCode::NOT_FOUND);
}

#[test]
fn test_render_import_map_dev_and_prod() {
    use dlabs_http::shell::render_import_map;
    use std::collections::HashMap;

    // 1. Dev mode (hot)
    let map_dev = render_import_map(Some("http://127.0.0.1:5173"), None, "");
    assert!(map_dev.contains(r#"<script type="importmap">"#));
    assert!(
        map_dev
            .contains(r#""svelte":"http://127.0.0.1:5173/resources/js/kernel/shared/svelte.js""#)
    );
    assert!(map_dev.contains(r#""svelte/internal/client":"http://127.0.0.1:5173/resources/js/kernel/shared/svelte-internal-client.js""#));
    assert!(
        map_dev
            .contains(r#""@dlabsos/ui":"http://127.0.0.1:5173/resources/js/kernel/shared/ui.js""#)
    );
    assert!(map_dev.contains(
        r#""@lucide/svelte":"http://127.0.0.1:5173/resources/js/kernel/shared/lucide.js""#
    ));

    // 2. Prod mode (manifest)
    let mut manifest = HashMap::new();
    manifest.insert(
        "resources/js/kernel/shared/ui.js".to_string(),
        serde_json::json!({ "file": "assets/ui-abc123.js" }),
    );
    manifest.insert(
        "resources/js/kernel/shared/svelte.js".to_string(),
        serde_json::json!({ "file": "assets/svelte-xyz789.js" }),
    );

    let map_prod = render_import_map(None, Some(&manifest), "/build");
    assert!(map_prod.contains(r#"<script type="importmap">"#));
    assert!(map_prod.contains(r#""svelte":"/build/assets/svelte-xyz789.js""#));
    assert!(map_prod.contains(r#""@dlabsos/ui":"/build/assets/ui-abc123.js""#));
}

#[tokio::test]
async fn test_shell_handler_snapshots_license_gate_once_per_day() {
    use tower::ServiceExt;

    let tmp = tempfile::tempdir().unwrap();
    let pool = dlabs_db::DbPool::connect(tmp.path().join("core.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let state = dlabs_http::AppState::new().with_db_pool(pool.clone());
    let app = dlabs_http::create_app(state);

    let count: i64 = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM license_gate_snapshots")
        .fetch_one(pool.inner())
        .await
        .unwrap();
    assert_eq!(count, 0);

    let response1 = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri("/")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response1.status(), StatusCode::OK);

    let count_after_first: i64 = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM license_gate_snapshots")
        .fetch_one(pool.inner())
        .await
        .unwrap();
    assert_eq!(count_after_first, 1);

    let response2 = app
        .oneshot(
            axum::http::Request::builder()
                .uri("/")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response2.status(), StatusCode::OK);

    let count_after_second: i64 = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM license_gate_snapshots")
        .fetch_one(pool.inner())
        .await
        .unwrap();
    assert_eq!(count_after_second, 1, "Snapshot must be recorded at most once per day");
}
