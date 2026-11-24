#![allow(clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use axum::http::header;
use axum::routing::get;
use dlabs_http::{AppState, create_app};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

async fn spawn_mock_legacy() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route("/up", get(|| async { (StatusCode::OK, "Application Up") }))
        .route(
            "/api/desktop-preferences/theme",
            get(|| async {
                axum::Json(serde_json::json!({
                    "theme": "dark",
                    "skin": "modern"
                }))
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    (addr, handle)
}

#[tokio::test]
async fn test_health_up_when_legacy_is_healthy() {
    let (legacy_addr, _handle) = spawn_mock_legacy().await;

    let forwarder = Arc::new(LegacyForwarder::new(legacy_addr.port()));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(
        forwarder,
        ownership,
        legacy_addr.port(),
        vec!["kernel-preferences".to_string()],
    );

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{core_addr}/_core/up"))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let json: serde_json::Value = resp.json().await.unwrap();

    assert_eq!(json["status"], "ok");
    assert_eq!(json["core"]["status"], "ok");
    assert_eq!(json["legacy"]["status"], "ok");
    assert_eq!(json["legacy"]["status_code"], 200);
}

#[tokio::test]
async fn test_health_degraded_when_legacy_is_down() {
    // Unbound port
    let dead_port = 59998;

    let forwarder = Arc::new(LegacyForwarder::new(dead_port));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(
        forwarder,
        ownership,
        dead_port,
        vec![],
    );

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{core_addr}/_core/up"))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let json: serde_json::Value = resp.json().await.unwrap();

    assert_eq!(json["status"], "degraded");
    assert_eq!(json["core"]["status"], "ok");
    assert_eq!(json["legacy"]["status"], "down");
    assert!(json["legacy"]["error"].is_string());
}

#[tokio::test]
async fn test_strangler_proxy_fallback_routing() {
    let (legacy_addr, _handle) = spawn_mock_legacy().await;

    let forwarder = Arc::new(LegacyForwarder::new(legacy_addr.port()));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(
        forwarder,
        ownership,
        legacy_addr.port(),
        vec!["kernel-preferences".to_string()],
    );

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{core_addr}/api/desktop-preferences/theme"))
        .header("Origin", format!("http://{core_addr}"))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(json["theme"], "dark");
    assert_eq!(json["skin"], "modern");
}

#[tokio::test]
async fn test_strangler_proxy_rejects_websocket_upgrade() {
    let (legacy_addr, _handle) = spawn_mock_legacy().await;

    let forwarder = Arc::new(LegacyForwarder::new(legacy_addr.port()));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(
        forwarder,
        ownership,
        legacy_addr.port(),
        vec!["kernel-preferences".to_string()],
    );

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{core_addr}/app/reverb-key"))
        .header(header::UPGRADE, "websocket")
        .header(header::CONNECTION, "Upgrade")
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(json["key"], "core.websocket_not_proxied");
}
