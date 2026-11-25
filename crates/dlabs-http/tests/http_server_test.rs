#![allow(clippy::unwrap_used)]

use axum::http::StatusCode;
use dlabs_http::{AppState, create_app};
use tokio::net::TcpListener;

#[tokio::test]
async fn test_health_up_native_core() {
    let state = AppState::new();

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
    assert_eq!(json["legacy"]["status"], "retired");
}

#[tokio::test]
async fn test_unhandled_route_returns_not_found() {
    let state = AppState::new();

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{core_addr}/api/non-existent-route"))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(json["error"], "Not Found");
}
