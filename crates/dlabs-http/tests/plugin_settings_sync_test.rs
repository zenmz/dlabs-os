#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_plugin_host::{CompileCache, HostEngine, PluginHostManager, PluginHostServices};
use serde_json::json;
use tower::ServiceExt;

#[tokio::test]
async fn locale_change_reaches_running_plugins_without_restart() {
    let temp = tempfile::tempdir().unwrap();
    let pool = dlabs_db::DbPool::connect(&temp.path().join("core.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let manager = Arc::new(PluginHostManager::with_services(
        Arc::new(HostEngine::new().unwrap()),
        Arc::new(CompileCache::new(temp.path().join("cache"))),
        Arc::new(PluginHostServices::default()),
    ));
    let state = dlabs_http::AppState::new()
        .with_workspace_root(temp.path().to_path_buf())
        .with_db_pool(pool)
        .with_plugin_manager(Arc::clone(&manager));
    let app = dlabs_http::create_app(state);

    let req = Request::builder()
        .uri("/api/desktop-preferences/locale")
        .method("PUT")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("x-requested-with", "XMLHttpRequest")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(json!({ "locale": "id" }).to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let settings = manager.services().settings.read().await;
    assert_eq!(settings.get("locale").map(String::as_str), Some("\"id\""));
}
