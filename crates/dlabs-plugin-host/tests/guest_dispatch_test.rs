#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use axum::body::to_bytes;
use dlabs_events::{CustomEvent, EventBus};
use dlabs_jobs::{EnqueueOptions, JobQueue};
use dlabs_plugin_host::cache::CompileCache;
use dlabs_plugin_host::dispatch::{P2P_INBOUND_EVENT, spawn_bus_dispatch, start_package_job_worker};
use dlabs_plugin_host::engine::HostEngine;
use dlabs_plugin_host::manager::PluginHostManager;
use dlabs_plugin_host::permissions::PackagePermissions;
use dlabs_plugin_host::state::PluginHostServices;
use serde_json::{Value, json};
use tokio::sync::broadcast;

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

struct Harness {
    _dir: tempfile::TempDir,
    manager: Arc<PluginHostManager>,
    bus: Arc<EventBus>,
    queue: JobQueue,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let core = dlabs_db::DbPool::connect(dir.path().join("core.sqlite")).await.unwrap();
    dlabs_jobs::init_jobs_table(&core).await.unwrap();
    let queue = JobQueue::new(core);
    let bus = Arc::new(EventBus::default());
    let services = Arc::new(PluginHostServices {
        base_packages_dir: dir.path().join("packages"),
        event_bus: bus.clone(),
        job_queue: Some(Arc::new(queue.clone())),
        ..Default::default()
    });
    let engine = Arc::new(HostEngine::new().unwrap());
    let cache = Arc::new(CompileCache::new(dir.path().join("cache")));
    let manager = Arc::new(PluginHostManager::with_services(engine, cache, services));
    Harness { _dir: dir, manager, bus, queue }
}

async fn load(manager: &PluginHostManager, slug: &str, permissions: PackagePermissions) {
    manager
        .load_package_with_options(slug, "1.0.0", TEST_GUEST_WASM, None, Some(permissions), None)
        .await
        .unwrap();
}

fn with_p2p(mailboxes: &[&str]) -> PackagePermissions {
    PackagePermissions {
        p2p: true,
        mailboxes: mailboxes.iter().map(|m| m.to_string()).collect(),
        ..PackagePermissions::default()
    }
}

fn frame(app: &str, id: &str) -> Value {
    json!({
        "type": "mailbox",
        "app": app,
        "msg_type": "chat_msg",
        "id": id,
        "payload": "{\"text\":\"hi\"}",
        "sender": "a".repeat(64),
    })
}

/// Bus events published by guests within `wait`, as `(name, payload)`.
async fn collect(rx: &mut broadcast::Receiver<CustomEvent>, wait: Duration) -> Vec<(String, Value)> {
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    while let Ok(Ok(event)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        seen.push((event.name, event.payload));
    }
    seen
}

async fn wait_for(rx: &mut broadcast::Receiver<CustomEvent>, name: &str, wait: Duration) -> Value {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        let event = tokio::time::timeout_at(deadline, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {name}"))
            .unwrap();
        if event.name == name {
            return event.payload;
        }
    }
}

#[tokio::test]
async fn inbound_frame_reaches_only_the_owning_package() {
    let h = harness().await;
    load(&h.manager, "owner", with_p2p(&["shared-app"])).await;
    load(&h.manager, "bystander", with_p2p(&[])).await;
    let no_p2p = PackagePermissions {
        mailboxes: HashSet::from(["owner".to_string()]),
        ..PackagePermissions::default()
    };
    load(&h.manager, "nop2p", no_p2p).await;
    let mut rx = h.bus.subscribe::<CustomEvent>().await;

    let own = frame("owner", "m-1");
    assert_eq!(h.manager.dispatch_p2p_frame(&own).await, Ok(1));
    let seen = collect(&mut rx, Duration::from_millis(500)).await;
    assert_eq!(seen.len(), 1, "exactly one package handles the frame: {seen:?}");
    assert_eq!(seen[0].0, "owner.event-seen");
    assert_eq!(seen[0].1["name"], P2P_INBOUND_EVENT);
    let delivered: Value = serde_json::from_str(seen[0].1["payload"].as_str().unwrap()).unwrap();
    assert_eq!(delivered, own);

    assert_eq!(h.manager.dispatch_p2p_frame(&frame("shared-app", "m-2")).await, Ok(1));
    let seen = collect(&mut rx, Duration::from_millis(500)).await;
    assert_eq!(seen.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["owner.event-seen"]);

    assert_eq!(h.manager.dispatch_p2p_frame(&frame("stranger", "m-3")).await, Ok(0));
    let mut not_mailbox = frame("owner", "m-4");
    not_mailbox["type"] = json!("doc");
    assert_eq!(h.manager.dispatch_p2p_frame(&not_mailbox).await, Ok(0));
    assert!(collect(&mut rx, Duration::from_millis(500)).await.is_empty());

    let apps = h.manager.mailbox_apps().await;
    assert_eq!(apps.into_iter().collect::<Vec<_>>(), ["bystander", "owner", "shared-app"]);
}

#[tokio::test]
async fn subscribed_bus_events_reach_guest_on_event() {
    let h = harness().await;
    let permissions = PackagePermissions {
        events: HashSet::from(["core.ping".to_string(), "dmarket.*".to_string()]),
        ..PackagePermissions::default()
    };
    load(&h.manager, "listener", permissions).await;
    let mut rx = h.bus.subscribe::<CustomEvent>().await;
    let task = spawn_bus_dispatch(h.manager.clone(), &h.bus);

    h.bus.publish_raw("core.ping", json!({"n": 1}));
    let seen = wait_for(&mut rx, "listener.event-seen", Duration::from_secs(5)).await;
    assert_eq!(seen["name"], "core.ping");

    h.bus
        .publish(CustomEvent { name: "dmarket.order_paid".into(), payload: json!({"id": 7}) })
        .await;
    let seen = wait_for(&mut rx, "listener.event-seen", Duration::from_secs(5)).await;
    assert_eq!(seen["name"], "dmarket.order_paid");
    assert_eq!(seen["payload"], "{\"id\":7}");

    h.bus.publish_raw("core.unrelated", json!({}));
    h.bus.publish_raw(P2P_INBOUND_EVENT, frame("listener", "x"));
    let rest = collect(&mut rx, Duration::from_millis(500)).await;
    assert!(rest.iter().all(|(name, _)| name != "listener.event-seen"), "{rest:?}");
    task.abort();
}

#[tokio::test]
async fn delayed_guest_job_runs_through_run_job() {
    let h = harness().await;
    load(&h.manager, "worker", PackagePermissions::allow_all()).await;
    let mut rx = h.bus.subscribe::<CustomEvent>().await;

    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/worker/cap/bus?action=enqueue-soon")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = h.manager.dispatch_http("worker", req).await;
    let body: Value = serde_json::from_slice(&to_bytes(resp.into_body(), 1 << 20).await.unwrap()).unwrap();
    let job_id: i64 = body["job_id"].as_str().unwrap().parse().unwrap();
    let job = h.queue.get_job(job_id).await.unwrap().unwrap();
    assert_eq!(job.job_type, "worker.echo");
    assert!(job.available_at > job.created_at, "job is delayed");

    let failing = h
        .queue
        .enqueue("worker.fail", "{}", EnqueueOptions { max_attempts: Some(1), ..Default::default() })
        .await
        .unwrap()
        .unwrap();

    let pool = start_package_job_worker(h.manager.clone(), h.queue.clone()).await;
    let ran = wait_for(&mut rx, "worker.job-ran", Duration::from_secs(10)).await;
    assert_eq!(ran["name"], "echo");
    assert_eq!(ran["payload"], "{\"n\":1}");

    let mut statuses = (String::new(), String::new());
    for _ in 0..50 {
        let done = h.queue.get_job(job_id).await.unwrap().unwrap();
        let failed = h.queue.get_job(failing).await.unwrap().unwrap();
        statuses = (done.status, failed.status);
        if statuses == ("completed".to_string(), "failed".to_string()) {
            assert!(failed.last_error.unwrap_or_default().contains("forced failure"));
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    pool.stop();
    assert_eq!(statuses, ("completed".to_string(), "failed".to_string()));
}

async fn start_p2p(base: &std::path::Path) -> Arc<dlabs_p2p::P2pHandle> {
    let dir = base.join("p2p");
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.json");
    std::fs::write(&config_path, br#"{"relay_mode":"disabled"}"#).unwrap();
    let config = dlabs_p2p::P2pConfig::new("127.0.0.1:0".parse().unwrap(), dir.join("identity.key"), config_path);
    Arc::new(dlabs_p2p::P2pNode::start(config).await.unwrap())
}

fn change_frame(topic: &str, key: &str, value: &str) -> Value {
    json!({
        "type": "change",
        "topic": topic,
        "key": key,
        "value": value,
    })
}

#[tokio::test]
async fn doc_join_routes_change_only_to_owner_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("core.sqlite");
    let core = dlabs_db::DbPool::connect(&db_path).await.unwrap();
    let p2p = start_p2p(dir.path()).await;
    let bus = Arc::new(EventBus::default());

    let services = Arc::new(PluginHostServices {
        base_packages_dir: dir.path().join("packages"),
        event_bus: bus.clone(),
        p2p: Some(p2p.clone()),
        ..Default::default()
    });
    let engine = Arc::new(HostEngine::new().unwrap());
    let cache = Arc::new(CompileCache::new(dir.path().join("cache")));
    let manager = Arc::new(PluginHostManager::with_services(engine.clone(), cache.clone(), services));
    manager.set_core_db(core.inner().clone()).await.unwrap();

    load(&manager, "owner", with_p2p(&[])).await;
    load(&manager, "bystander", with_p2p(&[])).await;
    load(&manager, "nop2p", PackagePermissions::default()).await;

    let topic_a = "aa".repeat(32);
    let unjoined_topic = "bb".repeat(32);

    // Permission check: p2p=false is refused.
    let denied_req = axum::extract::Request::builder()
        .method("GET")
        .uri(format!("/nop2p/cap/p2p-doc?action=join&topic={topic_a}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let denied_resp = manager.dispatch_http("nop2p", denied_req).await;
    let denied_json: Value = serde_json::from_slice(&to_bytes(denied_resp.into_body(), 1 << 20).await.unwrap()).unwrap();
    assert_eq!(denied_json["error"], "permission-denied: p2p");

    // Full doc round trip through the guest (join -> put -> put_many -> delete -> entries).
    let rt_req = axum::extract::Request::builder()
        .method("GET")
        .uri(format!("/owner/cap/p2p-doc?action=roundtrip&topic={topic_a}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let rt_resp = manager.dispatch_http("owner", rt_req).await;
    let rt_json: Value = serde_json::from_slice(&to_bytes(rt_resp.into_body(), 1 << 20).await.unwrap()).unwrap();
    assert_eq!(rt_json["status"], "ok", "unexpected response: {rt_json}");
    assert_eq!(rt_json["entries"], json!([["a", "1"], ["c", "3"]]));

    // Change frames on topic-a reach only `owner`; unjoined topics reach nobody.
    let mut rx = bus.subscribe::<CustomEvent>().await;
    let cf = change_frame(&topic_a, "a", "1");
    assert_eq!(manager.dispatch_p2p_frame(&cf).await, Ok(1));
    let seen = collect(&mut rx, Duration::from_millis(500)).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "owner.event-seen");
    assert_eq!(seen[0].1["name"], P2P_INBOUND_EVENT);
    let delivered: Value = serde_json::from_str(seen[0].1["payload"].as_str().unwrap()).unwrap();
    assert_eq!(delivered, cf);

    assert_eq!(manager.dispatch_p2p_frame(&change_frame(&unjoined_topic, "k", "v")).await, Ok(0));
    assert!(collect(&mut rx, Duration::from_millis(300)).await.is_empty());

    // Simulate host restart on the same core SQLite database.
    drop(manager);
    drop(core);
    let core2 = dlabs_db::DbPool::connect(&db_path).await.unwrap();
    let bus2 = Arc::new(EventBus::default());
    let services2 = Arc::new(PluginHostServices {
        base_packages_dir: dir.path().join("packages"),
        event_bus: bus2.clone(),
        p2p: Some(p2p.clone()),
        ..Default::default()
    });
    let manager2 = Arc::new(PluginHostManager::with_services(engine, cache, services2));
    manager2.set_core_db(core2.inner().clone()).await.unwrap();
    load(&manager2, "owner", with_p2p(&[])).await;
    load(&manager2, "bystander", with_p2p(&[])).await;

    let mut rx2 = bus2.subscribe::<CustomEvent>().await;
    assert_eq!(manager2.dispatch_p2p_frame(&cf).await, Ok(1));
    let seen2 = collect(&mut rx2, Duration::from_millis(500)).await;
    assert_eq!(seen2.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["owner.event-seen"]);

    // Uninstalling drops the package's topic ownership rows.
    manager2.drop_doc_topics("owner").await.unwrap();
    assert_eq!(manager2.dispatch_p2p_frame(&cf).await, Ok(0));
}
