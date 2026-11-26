#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use dlabs_db::DbPool;
use dlabs_http::{AppState, create_app};
use dlabs_p2p::{P2pConfig, P2pHandle, P2pNode};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpListener;

async fn start_node(dir: &Path) -> Arc<P2pHandle> {
    std::fs::create_dir_all(dir).unwrap();
    let config_path = dir.join("config.json");
    if !config_path.exists() {
        std::fs::write(&config_path, br#"{"relay_mode":"disabled"}"#).unwrap();
    }
    let config = P2pConfig::new(
        "127.0.0.1:0".parse().unwrap(),
        dir.join("identity.key"),
        config_path,
    );
    Arc::new(P2pNode::start(config).await.expect("start embedded p2p node"))
}

async fn spawn_app(node: Arc<P2pHandle>, pool: Option<DbPool>) -> String {
    let mut state = AppState::new().with_p2p_node(node);
    if let Some(pool) = pool {
        state = state.with_db_pool(pool);
    }
    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });
    base
}

async fn migrated_pool(dir: &Path) -> DbPool {
    let pool = DbPool::connect(dir.join("db.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    pool
}

struct Api {
    base: String,
    client: reqwest::Client,
}

impl Api {
    fn new(base: String) -> Self {
        Self { base, client: reqwest::Client::new() }
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let resp = self.client.get(format!("{}{path}", self.base)).send().await.unwrap();
        let status = resp.status();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Value) -> (StatusCode, Value) {
        let resp = self
            .client
            .request(method, format!("{}{path}", self.base))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(reqwest::Method::POST, path, body).await
    }

    async fn put(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(reqwest::Method::PUT, path, body).await
    }

    async fn delete(&self, path: &str) -> (StatusCode, Value) {
        let resp = self
            .client
            .delete(format!("{}{path}", self.base))
            .header("X-DLabsOS-Request", "1")
            .send()
            .await
            .unwrap();
        let status = resp.status();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    async fn contacts(&self) -> Vec<Value> {
        let (status, body) = self.get("/api/p2p/contacts").await;
        assert_eq!(status, StatusCode::OK);
        body.as_array().expect("plain array").clone()
    }

    async fn contact(&self, endpoint_id: &str) -> Option<Value> {
        self.contacts()
            .await
            .into_iter()
            .find(|c| c["endpoint_id"] == endpoint_id)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removed_trusted_contact_comes_back_untrusted_without_local_name() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let peer = "ab".repeat(32);

    // Trust is only granted through proven paths (pairing approval uses this unchecked upsert).
    node.contact_upsert(&peer, true).await.unwrap();
    let (status, _) = api
        .put(
            &format!("/api/p2p/contacts/{peer}/local-name"),
            json!({ "local_name": "Desk" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let contact = api.contact(&peer).await.expect("contact listed");
    assert_eq!(contact["trusted"], true);
    assert_eq!(contact["local_name"], "Desk");

    let (status, _) = api.delete(&format!("/api/p2p/contacts/{peer}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(api.contact(&peer).await.is_none());

    let (status, body) = api
        .post("/api/p2p/contacts", json!({ "endpoint_id": peer, "trusted": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "endpoint_id": peer }));
    let contact = api.contact(&peer).await.expect("contact re-added");
    assert_eq!(contact["trusted"], false);
    assert!(contact["local_name"].is_null());
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn contact_routes_validate_and_refuse_unproven_trust() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let peer = "a1".repeat(32);
    let own = node.endpoint_id().to_string();

    let (status, _) = api
        .post("/api/p2p/contacts", json!({ "endpoint_id": "A1".repeat(32) }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = api
        .post("/api/p2p/contacts", json!({ "endpoint_id": peer, "trusted": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(api.contact(&peer).await.is_none_or(|c| c["trusted"] == false));
    let (status, _) = api
        .post(
            "/api/p2p/contacts",
            json!({ "endpoint_id": peer, "trusted": true, "qr_nonce": "deadbeef" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "an unverifiable QR nonce is no proof");
    assert!(api.contact(&peer).await.is_none_or(|c| c["trusted"] == false));

    let (status, body) = api
        .put("/api/p2p/contacts/not-hex/local-name", json!({ "local_name": "x" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["message"], "endpoint_id invalid");
    let (status, _) = api
        .put(
            &format!("/api/p2p/contacts/{peer}/local-name"),
            json!({ "local_name": "n".repeat(121) }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = api.delete("/api/p2p/contacts/XYZ").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = api.delete(&format!("/api/p2p/contacts/{own}")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["key"], "p2p.contact_self_removal");
    assert_eq!(body["message"], "This node's own contact cannot be removed.");
    assert_eq!(body["params"], json!([]));
    assert!(api.contact(&own).await.is_some(), "own contact is kept");
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn contacts_are_sorted_searchable_and_exclude_stale() {
    let tmp = tempfile::tempdir().unwrap();
    let ghost = "cd".repeat(32);
    std::fs::write(
        tmp.path().join("liveness.json"),
        json!({ "peers": { (ghost.clone()): {
            "first_seen_ms": 1, "last_ok_ms": 0, "last_probe_ms": 1, "fail_streak": 10
        } } })
        .to_string(),
    )
    .unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let named = [("e1".repeat(32), "charlie"), ("e2".repeat(32), "Alpha"), ("e3".repeat(32), "bravo")];

    let (status, _) = api.post("/api/p2p/contacts", json!({ "endpoint_id": ghost })).await;
    assert_eq!(status, StatusCode::OK);
    for (id, name) in &named {
        let (status, _) = api.post("/api/p2p/contacts", json!({ "endpoint_id": id })).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = api
            .put(&format!("/api/p2p/contacts/{id}/local-name"), json!({ "local_name": name }))
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    let contacts = api.contacts().await;
    let ours: Vec<&str> = contacts
        .iter()
        .filter_map(|c| c["local_name"].as_str())
        .collect();
    assert_eq!(ours, ["Alpha", "bravo", "charlie"], "local name persists and sorts case-insensitively");
    assert!(contacts.iter().all(|c| c["endpoint_id"] != ghost), "stale contact excluded");
    let hidden = node.contact_list(true).await;
    let ghost_row = hidden.iter().find(|c| c["endpoint_id"] == ghost).expect("ghost still stored");
    assert_eq!(ghost_row["stale"], true);

    let (status, found) = api.get("/api/p2p/contacts/search?q=ALP").await;
    assert_eq!(status, StatusCode::OK);
    let found = found.as_array().expect("plain array");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["endpoint_id"], named[1].0);
    let (_, all) = api.get("/api/p2p/contacts/search?q=e").await;
    assert!(all.as_array().unwrap().iter().all(|c| c["endpoint_id"] != ghost));
    let (_, limited) = api.get("/api/p2p/contacts/search?q=e&limit=1").await;
    assert_eq!(limited.as_array().unwrap().len(), 1);
    for query in ["limit=0", "limit=101", "limit=abc"] {
        let (status, _) = api.get(&format!("/api/p2p/contacts/search?{query}")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
    let (status, _) = api
        .get(&format!("/api/p2p/contacts/search?q={}", "q".repeat(101)))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pins_survive_node_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let peer = "12".repeat(32);
    let other = "34".repeat(32);

    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let (status, _) = api.put(&format!("/api/p2p/pins/{peer}"), json!({ "pinned": true })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.put(&format!("/api/p2p/pins/{other}"), json!({ "pinned": true })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.put(&format!("/api/p2p/pins/{other}"), json!({ "pinned": false })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.put(&format!("/api/p2p/pins/{peer}"), json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, body) = api.get("/api/p2p/pins").await;
    assert_eq!(body, json!({ "pinned": [peer] }));
    node.shutdown().await;

    let restarted = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(restarted.clone(), None).await);
    let (status, body) = api.get("/api/p2p/pins").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "pinned": [peer] }));
    restarted.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ca_trust_issue_and_import_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let ca = "56".repeat(32);

    let (status, _) = api.post("/api/p2p/ca/trust", json!({ "ca_pubkey": "AB".repeat(32) })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api.post("/api/p2p/ca/trust", json!({ "ca_pubkey": ca })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.post("/api/p2p/ca/trust", json!({ "ca_pubkey": ca })).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = api.get("/api/p2p/ca/trust").await;
    assert_eq!(body, json!({ "trusted_ca_pubkeys": [ca] }));
    let (_, status_body) = api.get("/api/p2p/ca/status").await;
    assert_eq!(status_body["trusted_ca_pubkeys"], json!([ca]));
    assert_eq!(status_body["is_founder"], false);

    let (status, _) = api.delete(&format!("/api/p2p/ca/trust/{ca}")).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = api.get("/api/p2p/ca/trust").await;
    assert_eq!(body, json!({ "trusted_ca_pubkeys": [] }));

    let member = node.endpoint_id().to_string();
    let (status, _) = api.post("/api/p2p/ca/issue", json!({ "member_endpoint_id": "xyz" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, issued) = api
        .post("/api/p2p/ca/issue", json!({ "member_endpoint_id": member }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(issued["cert"]["payload"]["member_endpoint_id"], member);

    let (status, _) = api.post("/api/p2p/ca/import-cert", json!({ "cert": {} })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api
        .post("/api/p2p/ca/import-cert", json!({ "cert": issued["cert"] }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, status_body) = api.get("/api/p2p/ca/status").await;
    assert_eq!(status_body["is_founder"], true);
    assert_eq!(status_body["ca_pubkey"], issued["cert"]["ca_pubkey"]);
    assert_eq!(status_body["has_member_cert"], true);
    assert_eq!(status_body["member_endpoint_id"], member);
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn config_update_round_trips_through_config_json() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);

    let (status, before) = api.get("/api/p2p/config").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(before["relay_url"], "");
    assert_eq!(before["presence_url"], "http://dietnyaman.co.id:8084");
    assert!(before["nickname"].as_str().is_some_and(|n| !n.is_empty()));

    let (status, _) = api.put("/api/p2p/config", json!({ "nickname": "Alpha" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = api
        .put(
            "/api/p2p/config",
            json!({ "relay_url": "https://relay.example.test", "presence_url": "http://presence.example.test", "nickname": "  Alpha  " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "ok": true, "restart_required": true }));

    let (_, after) = api.get("/api/p2p/config").await;
    assert_eq!(
        after,
        json!({ "relay_url": "https://relay.example.test", "presence_url": "http://presence.example.test", "nickname": "Alpha" })
    );
    let on_disk: Value =
        serde_json::from_slice(&std::fs::read(tmp.path().join("config.json")).unwrap()).unwrap();
    assert_eq!(on_disk["presence_name"], "Alpha");
    assert_eq!(on_disk["relay_mode"], "disabled", "unrelated daemon keys are preserved");

    let (status, _) = api
        .put("/api/p2p/config", json!({ "relay_url": null, "presence_url": "" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, reset) = api.get("/api/p2p/config").await;
    assert_eq!(reset["relay_url"], "");
    assert_eq!(reset["presence_url"], "http://dietnyaman.co.id:8084");
    assert_eq!(reset["nickname"], "Alpha", "omitted nickname keeps the override");
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_pins_are_random_and_attempts_lock_out() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);

    let mut pins = Vec::new();
    for _ in 0..20 {
        let (status, created) = api.post("/api/p2p/pairing/create", json!({ "label": "Tablet" })).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["host"]["endpoint_id"], node.endpoint_id());
        assert_eq!(created["host"]["label"], "Tablet");
        assert_eq!(created["expires_in"], 300);
        let pin = created["pin"].as_str().unwrap().to_string();
        assert!(pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()));
        assert!(created["qr_payload"].as_str().unwrap().starts_with("dlabsos://pair?token="));
        pins.push(pin);
    }
    let distinct: HashSet<&String> = pins.iter().collect();
    assert_eq!(distinct.len(), pins.len());
    let values: Vec<u32> = pins.iter().map(|p| p.parse().unwrap()).collect();
    assert!(!values.windows(2).all(|w| w[0] < w[1]), "PINs must not follow a clock");
    assert!(values.iter().max().unwrap() - values.iter().min().unwrap() > 10_000);

    let (_, created) = api.post("/api/p2p/pairing/create", json!({})).await;
    let pin = created["pin"].as_str().unwrap();
    let token = created["token"].as_str().unwrap();
    for _ in 0..5 {
        let (status, _) = api
            .post("/api/p2p/pairing/join", json!({ "pin": pin, "endpoint_id": "not-hex" }))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, body) = api
        .post("/api/p2p/pairing/join", json!({ "pin": pin, "endpoint_id": "78".repeat(32) }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("attempt limit"));
    let (status, _) = api.get(&format!("/api/p2p/pairing/session/{token}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .post("/api/p2p/pairing/join", json!({ "pin": pin, "endpoint_id": "78".repeat(32) }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "cancelled PIN no longer resolves");
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_approval_trusts_the_client_on_the_native_node() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), None).await);
    let client = "9a".repeat(32);
    let client_ca = "bc".repeat(32);

    let (_, created) = api.post("/api/p2p/pairing/create", json!({ "label": null })).await;
    let token = created["token"].as_str().unwrap();

    let (status, _) = api.post("/api/p2p/pairing/join", json!({ "endpoint_id": client })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api
        .post("/api/p2p/pairing/confirm", json!({ "token": token, "approved": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "nothing to confirm before a join");

    let (status, joined) = api
        .post(
            "/api/p2p/pairing/join",
            json!({ "token": token, "endpoint_id": client.to_uppercase(), "name": "QA Tablet", "ca_pubkey": client_ca }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["status"], "requested");
    assert_eq!(joined["client"]["endpoint_id"], client);

    let (_, shown) = api.get(&format!("/api/p2p/pairing/session/{token}")).await;
    assert_eq!(shown["status"], "requested");

    let (status, _) = api
        .post("/api/p2p/pairing/confirm", json!({ "token": "missing", "approved": true }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api.post("/api/p2p/pairing/confirm", json!({ "token": token })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, confirmed) = api
        .post("/api/p2p/pairing/confirm", json!({ "token": token, "approved": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(confirmed["status"], "approved");

    let contact = api.contact(&client).await.expect("client added as contact");
    assert_eq!(contact["trusted"], true);
    assert_eq!(contact["local_name"], "QA Tablet");
    let (_, trust) = api.get("/api/p2p/ca/trust").await;
    assert_eq!(trust["trusted_ca_pubkeys"], json!([client_ca]));

    let (status, _) = api.post("/api/p2p/pairing/cancel", json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api.post("/api/p2p/pairing/cancel", json!({ "token": token })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.get(&format!("/api/p2p/pairing/session/{token}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, lan) = api.get("/api/p2p/pairing/lan-neighbors").await;
    assert_eq!(status, StatusCode::OK);
    assert!(lan["neighbors"].is_array());
    node.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_backed_profile_delegate_and_mailbox_maintenance() {
    let tmp = tempfile::tempdir().unwrap();
    let node = start_node(&tmp.path().join("p2p")).await;
    let pool = migrated_pool(tmp.path()).await;
    let api = Api::new(spawn_app(node.clone(), Some(pool.clone())).await);

    let (_, delegate) = api.get("/api/p2p/delegate-config").await;
    assert_eq!(delegate, json!({ "enabled": false, "mode": "off", "about": "", "progress": false }));
    let (status, _) = api.put("/api/p2p/delegate-config", json!({ "mode": "sometimes" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = api.put("/api/p2p/delegate-config", json!({ "enabled": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "enabled": true, "mode": "away", "about": "", "progress": false }));
    let (status, body) = api
        .put(
            "/api/p2p/delegate-config",
            json!({ "mode": "always", "about": "  I build the API. ", "progress": true, "timezone": "Asia/Jakarta" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "enabled": true, "mode": "always", "about": "I build the API.", "progress": true }));

    let (_, profile) = api.get("/api/p2p/agent-profile").await;
    assert_eq!(profile["name"], "DLabs AI Assistant");
    let (status, _) = api.put("/api/p2p/agent-profile", json!({ "role": "r".repeat(51) })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, updated) = api
        .put(
            "/api/p2p/agent-profile",
            json!({ "name": "  Reviewer ", "role": "", "capabilities": ["qa", "qa", "deploy"], "bio": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        updated,
        json!({
            "name": "Reviewer",
            "role": "general",
            "capabilities": ["qa", "deploy"],
            "bio": "Local AI assistant integrated with DLabsOS.",
        })
    );

    // A second app over the same database sees the persisted settings.
    let api2 = Api::new(spawn_app(node.clone(), Some(pool)).await);
    let (_, profile) = api2.get("/api/p2p/agent-profile").await;
    assert_eq!(profile["name"], "Reviewer");
    let (_, delegate) = api2.get("/api/p2p/delegate-config").await;
    assert_eq!(delegate, json!({ "enabled": true, "mode": "always", "about": "I build the API.", "progress": true }));

    let peer = "de".repeat(32);
    api.post("/api/p2p/contacts", json!({ "endpoint_id": peer })).await;
    let (status, agents) = api.get("/api/p2p/peer-agents").await;
    assert_eq!(status, StatusCode::OK);
    let agents = agents.as_array().unwrap();
    assert!(agents.iter().all(|a| a["endpoint_id"] != node.endpoint_id()));
    let agent = agents.iter().find(|a| a["endpoint_id"] == peer).expect("peer agent");
    assert_eq!(agent["role"], "peer_agent");
    assert_eq!(agent["online"], true);

    let (status, nonce) = api.post("/api/p2p/trust/qr-nonce", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nonce["nonce"].as_str().unwrap().len(), 32);

    let stale = tmp.path().join("p2p").join("mailbox_inbox").join("stale.json");
    std::fs::write(
        &stale,
        json!({ "app": "dchat", "msg_type": "t", "id": "1", "payload": "", "sender": "aa", "received_at": 1, "expires_at": i64::MAX }).to_string(),
    )
    .unwrap();
    let (status, diag) = api.get("/api/p2p/mailbox/diagnostics").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(diag["inbox_pending"], 1);
    assert_eq!(diag["app_distribution"]["dchat"], 1);
    assert_eq!(diag["health"], "healthy");
    assert!(diag["checked_at"].is_string());

    let (status, _) = api.post("/api/p2p/mailbox/compact", json!({ "max_age_hours": 0 })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, dry) = api.post("/api/p2p/mailbox/compact", json!({ "dry_run": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dry["files_removed"], 1);
    assert!(stale.exists());
    let (_, done) = api.post("/api/p2p/mailbox/compact", json!({})).await;
    assert_eq!(done["dry_run"], false);
    assert_eq!(done["files_removed"], 1);
    assert_eq!(done["remaining_inbox"], 0);
    assert!(!stale.exists());
    node.shutdown().await;
}
