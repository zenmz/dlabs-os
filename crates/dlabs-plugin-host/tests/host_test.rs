#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_plugin_host::ApiMessage;
use dlabs_plugin_host::{
    CompileCache, HostEngine, PackageLimits, PluginHostManager, plugin_router,
};
use http_body_util::BodyExt;
use std::sync::Arc;
use tower::ServiceExt;

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

async fn setup_test_host() -> (Arc<PluginHostManager>, axum::Router, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(temp_dir.path()));
    let manager = Arc::new(PluginHostManager::new(engine, cache));

    // Pre-load test guest
    manager
        .load_package(
            "test-plugin",
            "1.0.0",
            TEST_GUEST_WASM,
            Some(PackageLimits::default()),
        )
        .await
        .expect("load test package");

    let router = plugin_router(manager.clone());
    (manager, router, temp_dir)
}

#[tokio::test]
async fn test_json_response() {
    let (_manager, router, _temp) = setup_test_host().await;

    let req = Request::builder()
        .uri("/test-plugin/api/data")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let resp = router.oneshot(req).await.expect("dispatch request");

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "application/json"
    );

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["message"], "hello from test guest");
}

#[tokio::test]
async fn test_sse_streaming_response() {
    let (_manager, router, _temp) = setup_test_host().await;

    let req = Request::builder()
        .uri("/test-plugin/sse")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let resp = router.oneshot(req).await.expect("dispatch request");

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "text/event-stream; charset=utf-8"
    );

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(body_str.contains("event: message\ndata: {\"msg\":\"hello\"}\n\n"));
    assert!(body_str.contains("event: update\ndata: {\"count\":42}\n\n"));
}

#[tokio::test]
async fn test_trapping_guest_returns_500_plugin_guest_failed() {
    let (manager, router, _temp) = setup_test_host().await;

    let req = Request::builder()
        .uri("/test-plugin/trap")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let resp = router.oneshot(req).await.expect("dispatch request");

    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let api_message: ApiMessage = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(api_message.key, "plugin.guest_failed");

    // Metrics should record the trap and failure
    let metrics = manager.get_metrics("test-plugin").await.unwrap();
    assert!(metrics.traps_total >= 1);
    assert!(metrics.requests_failed >= 1);
}

#[tokio::test]
async fn test_epoch_timeout() {
    let (manager, router, _temp) = setup_test_host().await;

    // Load with 1 second timeout (10 ticks)
    manager
        .load_package(
            "timeout-plugin",
            "1.0.0",
            TEST_GUEST_WASM,
            Some(PackageLimits {
                memory_mb: 256,
                http_timeout_s: 1,
            }),
        )
        .await
        .unwrap();

    let req = Request::builder()
        .uri("/timeout-plugin/infinite")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let resp = router.oneshot(req).await.expect("dispatch timeout");
    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let api_message: ApiMessage = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(api_message.key, "plugin.guest_failed");

    let metrics = manager.get_metrics("timeout-plugin").await.unwrap();
    assert!(metrics.timeouts_total >= 1);
}

#[tokio::test]
async fn test_failure_isolation() {
    let (_manager, router, _temp) = setup_test_host().await;

    // 1. Send trapping request
    let trap_req = Request::builder()
        .uri("/test-plugin/trap")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let trap_resp = router
        .clone()
        .oneshot(trap_req)
        .await
        .expect("dispatch trap");
    assert_eq!(trap_resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 2. Immediately send normal request - must succeed with 200 without interference
    let ok_req = Request::builder()
        .uri("/test-plugin/data")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let ok_resp = router.oneshot(ok_req).await.expect("dispatch normal");
    assert_eq!(ok_resp.status(), StatusCode::OK);

    let body_bytes = ok_resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["status"], "ok");
}

#[tokio::test]
async fn test_200_concurrent_requests_succeed() {
    let (manager, router, _temp) = setup_test_host().await;

    const CONCURRENT_COUNT: usize = 200;
    let mut handles = Vec::with_capacity(CONCURRENT_COUNT);

    for i in 0..CONCURRENT_COUNT {
        let app = router.clone();
        handles.push(tokio::spawn(async move {
            let req = Request::builder()
                .uri(format!("/test-plugin/query?req={i}"))
                .method("GET")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap();

            let resp = app.oneshot(req).await.expect("dispatch request");
            assert_eq!(resp.status(), StatusCode::OK);

            let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
            let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
            assert_eq!(json["status"], "ok");
        }));
    }

    for handle in handles {
        handle.await.expect("task join");
    }

    // Wait briefly for all background task completions to settle
    let start = std::time::Instant::now();
    let mut metrics = manager.get_metrics("test-plugin").await.unwrap();
    while metrics.requests_active > 0 && start.elapsed() < std::time::Duration::from_secs(3) {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        metrics = manager.get_metrics("test-plugin").await.unwrap();
    }

    assert_eq!(metrics.requests_total, 200);
    assert_eq!(metrics.requests_failed, 0);
    assert_eq!(metrics.requests_active, 0);
}

#[tokio::test]
async fn test_compile_cache_persistence() {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(temp_dir.path()));

    // 1. Initial compilation populates disk cache
    let key = cache.compute_cache_key(TEST_GUEST_WASM);
    let cache_file = temp_dir.path().join("wasm").join(format!("{key}.bin"));
    assert!(!cache_file.exists());

    let _comp1 = cache
        .get_or_compile(engine.engine(), "test-plugin", TEST_GUEST_WASM)
        .expect("compile 1");
    assert!(cache_file.exists());

    // 2. Second request loads from cache file
    let _comp2 = cache
        .get_or_compile(engine.engine(), "test-plugin", TEST_GUEST_WASM)
        .expect("compile 2");
}

#[tokio::test]
async fn test_not_found_plugin() {
    let (_manager, router, _temp) = setup_test_host().await;

    let req = Request::builder()
        .uri("/unknown-slug/hello")
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();

    let resp = router.oneshot(req).await.expect("dispatch request");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let api_message: ApiMessage = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(api_message.key, "plugin.not_found");
}
