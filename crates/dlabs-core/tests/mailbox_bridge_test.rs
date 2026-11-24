#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_events::{EventBus, MailboxMessageReceived};
use dlabs_legacy::ownership::{ModuleState, OwnershipMap};
use dlabs_p2p::{P2pConfig, P2pNode};
use dlabs_core::MailboxBridge;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

#[tokio::test]
async fn test_mailbox_bridge_rust_owned_delivered_to_event_bus_and_not_legacy() {
    let tmp = tempdir().unwrap();
    let runtime_dir = tmp.path().to_path_buf();
    let identity_path = runtime_dir.join("identity.key");
    let config_path = runtime_dir.join("config.json");
    std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).unwrap();

    let config = P2pConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        identity: identity_path,
        allow_origin: "*".to_string(),
        p2p_port: 0,
        config: config_path,
        mailbox_router: None,
        mailbox_listener: None,
    };

    let p2p = P2pNode::start(config).await.expect("start p2p");
    let local_addr = p2p.local_addr();
    let endpoint_id = p2p.endpoint_id().to_string();

    // Configure ownership:
    // dchat -> legacy
    // licensing -> rust
    // dagent:task_handover -> rust
    // dagent:query -> legacy
    let ownership = Arc::new(
        OwnershipMap::default()
            .with_mailbox_rule("dchat", ModuleState::Legacy)
            .with_mailbox_rule("licensing", ModuleState::Rust)
            .with_mailbox_rule("dagent:task_handover", ModuleState::Rust)
            .with_mailbox_rule("dagent:query", ModuleState::Legacy),
    );

    let event_bus = EventBus::default();
    let mut rx = event_bus.subscribe::<MailboxMessageReceived>().await;

    let bridge = MailboxBridge::new(p2p.clone(), event_bus.clone(), ownership, vec![]);
    bridge.start().await;

    // Send a message using the P2P mailbox API to ourselves
    let client = reqwest::Client::new();

    // 1. Send "licensing" message (Rust-owned)
    let send_resp = client
        .post(format!("http://{local_addr}/mailbox/send"))
        .json(&json!({
            "recipient": endpoint_id,
            "app": "licensing",
            "msg_type": "license_grant",
            "id": "lic_123",
            "payload": json!({"license_key": "LK-ABC-123"}).to_string(),
        }))
        .send()
        .await
        .expect("send licensing mailbox");
    assert_eq!(send_resp.status(), 200);

    // Verify it arrives on EventBus
    let received = timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for event bus")
        .expect("channel closed");

    assert_eq!(received.app, "licensing");
    assert_eq!(received.msg_type, "license_grant");
    assert_eq!(received.message_id, "lic_123");
    assert_eq!(received.payload["license_key"], "LK-ABC-123");

    // Verify it is NOT present in legacy inbox list
    let inbox_resp = client
        .get(format!("http://{local_addr}/mailbox/inbox?app=licensing"))
        .send()
        .await
        .expect("get inbox");
    let inbox_json: serde_json::Value = inbox_resp.json().await.unwrap();
    assert_eq!(inbox_json["count"], 0);

    // 2. Send "dchat" message (Legacy-owned)
    let send_dchat = client
        .post(format!("http://{local_addr}/mailbox/send"))
        .json(&json!({
            "recipient": endpoint_id,
            "app": "dchat",
            "msg_type": "msg",
            "id": "chat_456",
            "payload": json!({"text": "hello from peer"}).to_string(),
        }))
        .send()
        .await
        .expect("send dchat mailbox");
    assert_eq!(send_dchat.status(), 200);

    // Verify it does NOT arrive on the Rust EventBus
    let rust_event = timeout(Duration::from_millis(300), rx.recv()).await;
    assert!(rust_event.is_err(), "legacy dchat must not be delivered to Rust EventBus");

    // Verify it IS present in legacy inbox list for p2p:listen
    let inbox_dchat = client
        .get(format!("http://{local_addr}/mailbox/inbox?app=dchat"))
        .send()
        .await
        .expect("get dchat inbox");
    let dchat_json: serde_json::Value = inbox_dchat.json().await.unwrap();
    assert_eq!(dchat_json["count"], 1);
    assert_eq!(dchat_json["items"][0]["id"], "chat_456");

    p2p.shutdown().await;
}

#[tokio::test]
async fn test_mailbox_bridge_switch_to_rust_and_drain_no_double_delivery_or_loss() {
    let tmp = tempdir().unwrap();
    let runtime_dir = tmp.path().to_path_buf();
    let identity_path = runtime_dir.join("identity.key");
    let config_path = runtime_dir.join("config.json");
    std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).unwrap();

    let config = P2pConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        identity: identity_path,
        allow_origin: "*".to_string(),
        p2p_port: 0,
        config: config_path,
        mailbox_router: None,
        mailbox_listener: None,
    };

    let p2p = P2pNode::start(config).await.expect("start p2p");
    let local_addr = p2p.local_addr();
    let endpoint_id = p2p.endpoint_id().to_string();

    let client = reqwest::Client::new();

    // 1. Initially send message while kind is legacy (or unconfigured)
    let send_resp = client
        .post(format!("http://{local_addr}/mailbox/send"))
        .json(&json!({
            "recipient": endpoint_id,
            "app": "orders",
            "msg_type": "new_order",
            "id": "order_789",
            "payload": json!({"order_id": "ORD-1"}).to_string(),
        }))
        .send()
        .await
        .expect("send order");
    assert_eq!(send_resp.status(), 200);
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Message sits in inbox
    let inbox = client
        .get(format!("http://{local_addr}/mailbox/inbox?app=orders"))
        .send()
        .await
        .expect("get inbox");
    let inbox_json: serde_json::Value = inbox.json().await.unwrap();
    assert_eq!(inbox_json["count"], 1);

    // 2. Cut over the kind to Rust
    let ownership = Arc::new(
        OwnershipMap::default()
            .with_mailbox_rule("orders", ModuleState::Rust),
    );

    let event_bus = EventBus::default();
    let mut rx = event_bus.subscribe::<MailboxMessageReceived>().await;

    // Start bridge: it must drain the pending item immediately!
    let bridge = MailboxBridge::new(p2p.clone(), event_bus.clone(), ownership, vec![]);
    bridge.start().await;

    // Verify the pending message arrived on EventBus during startup drain
    let received = timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for drained event")
        .expect("channel closed");

    assert_eq!(received.app, "orders");
    assert_eq!(received.message_id, "order_789");
    assert_eq!(received.payload["order_id"], "ORD-1");

    // Verify it was ACKed and removed from inbox (never delivered twice)
    let inbox_after = client
        .get(format!("http://{local_addr}/mailbox/inbox?app=orders"))
        .send()
        .await
        .expect("get inbox after");
    let after_json: serde_json::Value = inbox_after.json().await.unwrap();
    assert_eq!(after_json["count"], 0);

    // Verify another drain round doesn't produce duplicates
    let second_rx = timeout(Duration::from_millis(200), rx.recv()).await;
    assert!(second_rx.is_err(), "must not deliver duplicate messages");

    p2p.shutdown().await;
}

#[tokio::test]
async fn test_mailbox_bridge_force_legacy_override() {
    let tmp = tempdir().unwrap();
    let runtime_dir = tmp.path().to_path_buf();
    let identity_path = runtime_dir.join("identity.key");
    let config_path = runtime_dir.join("config.json");
    std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).unwrap();

    let config = P2pConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        identity: identity_path,
        allow_origin: "*".to_string(),
        p2p_port: 0,
        config: config_path,
        mailbox_router: None,
        mailbox_listener: None,
    };

    let p2p = P2pNode::start(config).await.expect("start p2p");
    let local_addr = p2p.local_addr();
    let endpoint_id = p2p.endpoint_id().to_string();

    // Declare licensing as Rust in ownership, but force it to legacy via force_legacy
    let ownership = Arc::new(
        OwnershipMap::default()
            .with_mailbox_rule("licensing", ModuleState::Rust),
    );

    let event_bus = EventBus::default();
    let mut rx = event_bus.subscribe::<MailboxMessageReceived>().await;

    let bridge = MailboxBridge::new(
        p2p.clone(),
        event_bus.clone(),
        ownership,
        vec!["licensing".to_string()], // force legacy!
    );
    bridge.start().await;

    let client = reqwest::Client::new();
    let send_resp = client
        .post(format!("http://{local_addr}/mailbox/send"))
        .json(&json!({
            "recipient": endpoint_id,
            "app": "licensing",
            "msg_type": "cert",
            "id": "cert_1",
            "payload": "dummy_payload",
        }))
        .send()
        .await
        .expect("send");
    assert_eq!(send_resp.status(), 200);

    // Must NOT reach EventBus because force_legacy kept it on legacy
    let rust_event = timeout(Duration::from_millis(300), rx.recv()).await;
    assert!(rust_event.is_err());

    // Must be in inbox for legacy p2p:listen
    let inbox = client
        .get(format!("http://{local_addr}/mailbox/inbox?app=licensing"))
        .send()
        .await
        .expect("get inbox");
    let inbox_json: serde_json::Value = inbox.json().await.unwrap();
    assert_eq!(inbox_json["count"], 1);

    p2p.shutdown().await;
}
