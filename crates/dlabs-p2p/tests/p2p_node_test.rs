#![allow(clippy::unwrap_used)]

use dlabs_p2p::{P2pConfig, P2pNode};
use std::time::Duration;
use tempfile::tempdir;

#[tokio::test]
async fn test_p2p_node_in_process_lifecycle_and_api() {
    let tmp = tempdir().unwrap();
    let runtime_dir = tmp.path().to_path_buf();
    let identity_path = runtime_dir.join("identity.key");
    let config_path = runtime_dir.join("config.json");

    // Write a minimal config.json
    std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).unwrap();

    let config = P2pConfig {
        addr: "127.0.0.1:0".parse().unwrap(), // ephemeral port
        identity: identity_path,
        allow_origin: "*".to_string(),
        p2p_port: 0,
        config: config_path,
        mailbox_router: None,
        mailbox_listener: None,
    };

    let handle = P2pNode::start(config).await.expect("start P2P node");

    let endpoint_id = handle.endpoint_id().to_string();
    assert_eq!(endpoint_id.len(), 64, "endpoint_id must be 64-char hex");

    let local_addr = handle.local_addr();
    assert_ne!(local_addr.port(), 0, "must bind to a real port");

    // 1. Verify HTTP /healthz and /identity endpoints
    let client = reqwest::Client::new();
    let health_resp = client
        .get(format!("http://{local_addr}/healthz"))
        .send()
        .await
        .expect("send /healthz");
    assert_eq!(health_resp.status(), 200);
    assert_eq!(health_resp.text().await.unwrap(), "ok");

    let identity_resp = client
        .get(format!("http://{local_addr}/identity"))
        .send()
        .await
        .expect("send /identity");
    assert_eq!(identity_resp.status(), 200);
    let id_json: serde_json::Value = identity_resp.json().await.unwrap();
    assert_eq!(id_json["endpoint_id"], endpoint_id);

    // 2. Test Rust Doc API
    let topic = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    handle.doc_join(topic, &[]).await.expect("join doc");
    handle
        .doc_put(topic, "greeting", "hello world")
        .await
        .expect("put doc");

    let entries = handle.doc_get_entries(topic).await.expect("get entries");
    assert_eq!(entries.get("greeting").map(|s| s.as_str()), Some("hello world"));

    handle
        .doc_put_many(
            topic,
            vec![
                ("key1".to_string(), "val1".to_string()),
                ("key2".to_string(), "val2".to_string()),
            ],
        )
        .await
        .expect("put many");
    let entries_after = handle.doc_get_entries(topic).await.expect("get entries after");
    assert_eq!(entries_after.get("key1").map(|s| s.as_str()), Some("val1"));
    assert_eq!(entries_after.get("key2").map(|s| s.as_str()), Some("val2"));

    handle.doc_delete(topic, "key1").await.expect("delete doc entry");
    let entries_after_del = handle.doc_get_entries(topic).await.expect("get entries after del");
    assert_eq!(entries_after_del.get("key1"), None);

    // 3. Test Rust Feed API
    let feed_id = "feed_test_0123456789abcdef0123456789abcdef0123456789abcdef01234567";
    let event_id = handle
        .feed_append("test_app", feed_id, b"feed content", &[])
        .await
        .expect("feed append");
    assert_eq!(event_id.len(), 64);

    let heads = handle.feed_heads(feed_id);
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0]["event_id"], event_id);

    let event = handle.feed_get(feed_id, &event_id);
    assert!(event.is_some());

    // 4. Test Rust Blobs API
    let blob_data = bytes::Bytes::from_static(b"sample blob payload for testing");
    let blob_id = handle
        .blob_send(&endpoint_id, "text/plain", blob_data.clone())
        .await
        .expect("blob send");
    assert_eq!(blob_id.len(), 64);

    let read_blob = handle.blob_get(&blob_id).await;
    assert_eq!(read_blob, Some(blob_data));

    // 5. Test Rust Contacts API
    let contact_peer = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    handle
        .contact_upsert(contact_peer, false)
        .await
        .expect("upsert contact");

    let contacts = handle.contact_list(true).await;
    assert!(contacts.iter().any(|c| c["endpoint_id"] == contact_peer));

    let search_results = handle.contact_search("aaaa", 20).await.expect("search contacts");
    assert!(search_results.iter().any(|c| c["endpoint_id"] == contact_peer));

    handle
        .contact_remove(contact_peer)
        .await
        .expect("remove contact");
    let contacts_after = handle.contact_list(true).await;
    assert!(!contacts_after.iter().any(|c| c["endpoint_id"] == contact_peer));

    // 6. Test Rust Mailbox API
    let outbox_count = handle.mailbox_outbox_count();
    assert_eq!(outbox_count, 0);

    let inbox = handle.mailbox_inbox_list("test_app", 10);
    assert!(inbox.is_empty());

    let acked = handle.mailbox_inbox_ack("test_app", "msg_1");
    assert!(!acked);

    // 7. Test Shutdown
    handle.shutdown().await;

    // After shutdown, HTTP requests fail
    tokio::time::sleep(Duration::from_millis(50)).await;
    let fail_resp = client.get(format!("http://{local_addr}/healthz")).send().await;
    assert!(fail_resp.is_err(), "server should be stopped after shutdown");
}

#[tokio::test]
async fn a_local_put_stores_the_bytes_by_hash_with_its_mime() {
    let tmp = tempdir().unwrap();
    let runtime_dir = tmp.path().to_path_buf();
    let config_path = runtime_dir.join("config.json");
    std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).unwrap();
    let handle = P2pNode::start(P2pConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        identity: runtime_dir.join("identity.key"),
        allow_origin: "*".to_string(),
        p2p_port: 0,
        config: config_path,
        mailbox_router: None,
        mailbox_listener: None,
    })
    .await
    .expect("start P2P node");

    let bytes = b"\x89PNG\r\n\x1a\n not really a png";
    let id = handle.blob_put_local("image/png", bytes).expect("put");
    {
        use sha2::Digest;
        let expected: String = sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(id, expected, "content addressed");
    }
    assert!(handle.blob_has(&id));
    assert_eq!(handle.blob_get(&id).await.unwrap().as_ref(), bytes);
    assert_eq!(handle.blob_mime(&id).as_deref(), Some("image/png"));

    // Same bytes again: one copy, same id; an empty mime falls back to octet-stream.
    let again = handle.blob_put_local("", bytes).expect("put again");
    assert_eq!(again, id);
    assert_eq!(handle.blob_mime(&id).as_deref(), Some("application/octet-stream"));

    // Unknown or malformed ids answer nothing instead of guessing.
    assert_eq!(handle.blob_mime("nope"), None);
    assert_eq!(handle.blob_mime(&"0".repeat(64)), None);
    assert!(handle.blob_put_local("image/png", &vec![7u8; 64 * 1024 * 1024 + 1]).is_err());
}
