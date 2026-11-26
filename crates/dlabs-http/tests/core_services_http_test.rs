#![allow(clippy::unwrap_used)]

use axum::http::StatusCode;
use dlabs_http::{AppState, create_app};
use serde_json::json;
use tokio::net::TcpListener;

async fn spawn_test_server() -> (String, tokio::task::JoinHandle<()>) {
    let state = AppState::new();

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
    assert_eq!(json["status"], "offline");
    assert_eq!(json["self_endpoint_id"], "");
    assert!(json["daemon_base"].is_string());

    // 2. GET /api/p2p/contacts
    let resp = client
        .get(format!("{base_url}/api/p2p/contacts"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let contacts_json: serde_json::Value = resp.json().await.unwrap();
    assert!(contacts_json.is_array());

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
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    sqlx::query(
        "INSERT INTO license_entitlement_cache (license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code) \
         VALUES ('lic-1', 'plugin:foo', 'nodeA', 'lifetime', 'active', NULL, NULL)",
    )
    .execute(db.pool().inner())
    .await
    .unwrap();
    let app = create_app(AppState::new().with_db_pool(db.pool().clone()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let _handle = tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });
    let client = reqwest::Client::new();
    let get = |path: &str| client.get(format!("{base_url}{path}")).send();

    // 1. GET /api/licenses/status: store summary + server-side gate config
    let resp = get("/api/licenses/status").await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let status_json: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(status_json["issuer_events_valid"], 0);
    assert_eq!(status_json["authority_events_quarantined"], 0);
    assert_eq!(status_json["forked_issuers"], json!([]));
    assert_eq!(status_json["entitlements"][0]["license_id"], "lic-1");
    assert_eq!(status_json["core_gate"], false);
    assert!(status_json["recovery_surfaces"].as_array().unwrap().contains(&json!("dmarket")));
    assert_eq!(status_json["freshness"]["stale"], true);

    // 2. Entitlements: raw cache row or absent
    let ent_json: serde_json::Value = get("/api/licenses/entitlements/core.pro").await.unwrap().json().await.unwrap();
    assert_eq!(ent_json, json!({ "state": "absent", "product_id": "core.pro" }));
    let ent_json: serde_json::Value = get("/api/licenses/entitlements/plugin:foo").await.unwrap().json().await.unwrap();
    assert_eq!(ent_json["license_id"], "lic-1");
    assert_eq!(ent_json["state"], "active");

    // 3. Decision reads the store
    let decision: serde_json::Value = get("/api/licenses/decision/plugin:foo").await.unwrap().json().await.unwrap();
    assert_eq!(decision["status"], "active");
    assert_eq!(decision["allowed"], true);
    assert_eq!(decision["license_id"], "lic-1");
    let decision: serde_json::Value = get("/api/licenses/decision/dlabsos-core").await.unwrap().json().await.unwrap();
    assert_eq!(decision["status"], "absent");
    assert_eq!(decision["allowed"], false);

    // 4. Require without XMLHttpRequest header -> 403
    let resp = client
        .post(format!("{base_url}/api/licenses/decision/dlabsos-core/require"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 5. Require starts the configured core trial once; status then reads it without starting another
    for _ in 0..2 {
        let resp = client
            .post(format!("{base_url}/api/licenses/decision/dlabsos-core/require"))
            .header("X-Requested-With", "XMLHttpRequest")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let decision: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(decision["status"], "trial");
        assert_eq!(decision["allowed"], true);
        assert_eq!(decision["trial"]["days_left"], 30);
    }
    let trials: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_trials")
        .fetch_one(db.pool().inner())
        .await
        .unwrap();
    assert_eq!(trials, 1);
    let decision: serde_json::Value = get("/api/licenses/decision/dlabsos-core").await.unwrap().json().await.unwrap();
    assert_eq!(decision["status"], "trial");

    // 6. Events
    assert_eq!(get("/api/licenses/events").await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
    let events: serde_json::Value = get("/api/licenses/events?issuer=deadbeef").await.unwrap().json().await.unwrap();
    assert_eq!(events, json!([]));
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
