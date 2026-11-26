#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use dlabs_http::{AppState, create_app};
use dlabs_p2p::{P2pConfig, P2pHandle, P2pNode};
use serde_json::{Value, json};
use tokio::net::TcpListener;

async fn start_node(base: &Path) -> Arc<P2pHandle> {
    let dir = base.join("p2p");
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.json");
    if !config_path.exists() {
        std::fs::write(&config_path, br#"{"relay_mode":"disabled"}"#).unwrap();
    }
    let config = P2pConfig::new("127.0.0.1:0".parse().unwrap(), dir.join("identity.key"), config_path);
    Arc::new(P2pNode::start(config).await.expect("start embedded p2p node"))
}

fn store_blob(base: &Path, id: &str) {
    let incoming = base.join("p2p/incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    std::fs::write(incoming.join(id), b"payload").unwrap();
}

/// A source that reports one stored blob and counts how often the registry consulted it.
fn counting_source(id: &str, seen: &Arc<AtomicUsize>) -> dlabs_http::p2p_pins::PinSource {
    let (id, seen) = (id.to_string(), Arc::clone(seen));
    Arc::new(move || {
        let (id, seen) = (id.clone(), Arc::clone(&seen));
        Box::pin(async move {
            seen.fetch_add(1, Ordering::SeqCst);
            Ok(vec![id])
        })
    })
}

#[tokio::test]
async fn boot_sync_pins_what_a_registered_source_reports() {
    let dir = tempfile::tempdir().unwrap();
    let node = start_node(dir.path()).await;
    let blob = "ab".repeat(32);
    store_blob(dir.path(), &blob);

    let state = AppState::new().with_p2p_node(Arc::clone(&node));
    let seen = Arc::new(AtomicUsize::new(0));
    state.pinned_blobs.register("test", counting_source(&blob, &seen));

    dlabs_http::p2p_pins::sync_at_boot(&state).await;

    assert_eq!(seen.load(Ordering::SeqCst), 1, "the boot sync consults the source once");
    assert!(node.blob_pins().contains(&blob), "the boot sync pins what the source reports");
}

#[tokio::test]
async fn the_sync_route_reuses_the_state_registry_across_requests() {
    let dir = tempfile::tempdir().unwrap();
    let node = start_node(dir.path()).await;
    let blob = "cd".repeat(32);
    store_blob(dir.path(), &blob);

    let state = AppState::new().with_p2p_node(node);
    let seen = Arc::new(AtomicUsize::new(0));
    state.pinned_blobs.register("test", counting_source(&blob, &seen));

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });

    let client = reqwest::Client::new();
    let sync = || {
        client
            .post(format!("{base}/api/p2p/blobs/pins/sync"))
            .header("host", "localhost")
            .header("sec-fetch-site", "same-origin")
            .json(&json!({ "prune": false }))
    };

    for attempt in 0..2 {
        let resp = sync().send().await.unwrap();
        assert_eq!(resp.status(), 200);
        let report: Value = resp.json().await.unwrap();
        assert_eq!(report["required"], 1, "attempt {attempt} keeps the source registered on the state");
        assert_eq!(seen.load(Ordering::SeqCst), attempt + 1);
    }
}
