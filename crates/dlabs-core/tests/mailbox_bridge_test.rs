#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_events::{EventBus, MailboxMessageReceived};
use dlabs_p2p::{P2pConfig, P2pNode};
use dlabs_core::MailboxBridge;
use serde_json::json;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

#[tokio::test]
async fn test_mailbox_bridge_delivered_to_event_bus() {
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

    let event_bus = EventBus::default();
    let mut rx = event_bus.subscribe::<MailboxMessageReceived>().await;

    let bridge = MailboxBridge::new(p2p.clone(), event_bus.clone());
    bridge.start().await;

    // Send a message using the P2P mailbox API to ourselves
    let client = reqwest::Client::new();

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

    p2p.shutdown().await;
}

#[tokio::test]
async fn test_mailbox_bridge_drain_no_double_delivery_or_loss() {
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

    // 1. Send message before bridge is started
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

    let event_bus = EventBus::default();
    let mut rx = event_bus.subscribe::<MailboxMessageReceived>().await;

    // Start bridge: it must drain the pending item immediately!
    let bridge = MailboxBridge::new(p2p.clone(), event_bus.clone());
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
