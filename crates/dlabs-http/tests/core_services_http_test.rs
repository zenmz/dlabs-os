#![allow(clippy::unwrap_used)]

use axum::http::StatusCode;
use dlabs_http::{AppState, create_app};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use serde_json::json;
use std::sync::Arc;
use tokio::net::TcpListener;

async fn spawn_test_server() -> (String, tokio::task::JoinHandle<()>) {
    let dummy_port = 59990;
    let forwarder = Arc::new(LegacyForwarder::new(dummy_port));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(forwarder, ownership, dummy_port, vec![]);

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{addr}");

    let handle = tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    (base_url, handle)
}

#[tokio::test]
async fn test_p2p_http_endpoints() {
    let (base_url, _handle) = spawn_test_server().await;
    let client = reqwest::Client::new();

    // 1. GET /api/p2p/info
    let resp = client
        .get(format!("{base_url}/api/p2p/info"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(json["status"], "online");
    assert!(json["self_endpoint_id"].is_string());
    assert!(json["daemon_base"].is_string());

    // 2. GET /api/p2p/contacts
    let resp = client
        .get(format!("{base_url}/api/p2p/contacts"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let contacts_json: serde_json::Value = resp.json().await.unwrap();
    assert!(contacts_json["contacts"].is_array());

    // 3. GET /api/p2p/ca/status
    let resp = client
        .get(format!("{base_url}/api/p2p/ca/status"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ca_json: serde_json::Value = resp.json().await.unwrap();
    assert!(ca_json["is_valid"].is_boolean());
    assert!(ca_json["founder"].is_boolean());

    // 4. POST /api/p2p/pairing/create
    let resp = client
        .post(format!("{base_url}/api/p2p/pairing/create"))
        .header("X-Requested-With", "XMLHttpRequest")
        .json(&json!({ "label": "Test Device" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let session_json: serde_json::Value = resp.json().await.unwrap();
    assert!(session_json["token"].is_string());
    assert!(session_json["pin"].is_string());
    assert!(session_json["qr_payload"].is_string());

    let token = session_json["token"].as_str().unwrap();

    // 5. POST /api/p2p/pairing/cancel
    let resp = client
        .post(format!("{base_url}/api/p2p/pairing/cancel"))
        .json(&json!({ "token": token }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 6. GET /api/p2p/pairing/lan-neighbors
    let resp = client
        .get(format!("{base_url}/api/p2p/pairing/lan-neighbors"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_licensing_http_endpoints() {
    let (base_url, _handle) = spawn_test_server().await;
    let client = reqwest::Client::new();

    // 1. GET /api/licenses/status
    let resp = client
        .get(format!("{base_url}/api/licenses/status"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let status_json: serde_json::Value = resp.json().await.unwrap();
    assert!(status_json["status_summary"].is_object());
    assert!(status_json["recovery_surfaces"].is_array());

    // 2. GET /api/licenses/entitlements/core.pro
    let resp = client
        .get(format!("{base_url}/api/licenses/entitlements/core.pro"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ent_json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(ent_json["product_id"], "core.pro");
    assert_eq!(ent_json["state"], "absent");

    // 3. POST /api/licenses/decision/core.pro/require without XMLHttpRequest header -> 403
    let resp = client
        .post(format!("{base_url}/api/licenses/decision/core.pro/require"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 4. POST /api/licenses/decision/core.pro/require with XMLHttpRequest header
    let resp = client
        .post(format!("{base_url}/api/licenses/decision/core.pro/require"))
        .header("X-Requested-With", "XMLHttpRequest")
        .send()
        .await
        .unwrap();
    assert!(resp.status() == StatusCode::OK || resp.status() == StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_ai_http_endpoints() {
    let (base_url, _handle) = spawn_test_server().await;
    let client = reqwest::Client::new();

    // 1. GET /api/ai/config
    let resp = client
        .get(format!("{base_url}/api/ai/config"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let config_json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(config_json["default_provider"], "claude");

    // 2. GET /api/ai/status
    let resp = client
        .get(format!("{base_url}/api/ai/status"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let status_json: serde_json::Value = resp.json().await.unwrap();
    assert!(status_json["claude"].is_object());
    assert!(status_json["codex"].is_object());

    // 3. POST /api/ai/one-shot
    let resp = client
        .post(format!("{base_url}/api/ai/one-shot"))
        .json(&json!({ "text": "Test AI one-shot invocation" }))
        .send()
        .await
        .unwrap();
    // One-shot will respond OK or 503 depending on whether candidate binary exists locally
    assert!(resp.status() == StatusCode::OK || resp.status() == StatusCode::SERVICE_UNAVAILABLE);
}
