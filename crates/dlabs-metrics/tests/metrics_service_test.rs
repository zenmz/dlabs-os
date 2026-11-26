#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_metrics::{
    Event, MetricsConfig, MetricsHandle, MetricsServer, MetricsStore, NetUsage, Sample, Usage,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

fn test_config(db_path: PathBuf) -> MetricsConfig {
    MetricsConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        interval: Duration::from_millis(50),
        idle_interval: Duration::from_millis(200),
        history_size: 10,
        db_path,
        persist_interval: Duration::from_millis(100),
        retention: Duration::from_secs(3600),
        proc_interval: Duration::from_millis(300),
        allow_origin: "*".to_string(),
        ..MetricsConfig::default()
    }
}

async fn get_json(client: &reqwest::Client, handle: &MetricsHandle, path: &str) -> (u16, Value) {
    let res = client
        .get(format!("http://{}{path}", handle.local_addr()))
        .send()
        .await
        .expect("request");
    let status = res.status().as_u16();
    (status, res.json().await.unwrap_or(Value::Null))
}

/// Reads SSE chunks until one satisfies `pred`.
async fn read_until(res: &mut reqwest::Response, pred: impl Fn(&str) -> bool) -> String {
    timeout(Duration::from_secs(10), async {
        loop {
            let chunk = res.chunk().await.expect("chunk").expect("stream ended");
            let text = String::from_utf8_lossy(&chunk).into_owned();
            if pred(&text) {
                return text;
            }
        }
    })
    .await
    .expect("timed out waiting for sse frame")
}

#[tokio::test(flavor = "multi_thread")]
async fn endpoints_and_lean_and_detail_streams() {
    let tmp = tempdir().unwrap();
    let handle = MetricsServer::start(test_config(tmp.path().join("metrics.sqlite")))
        .await
        .expect("start server");
    let addr = handle.local_addr();
    let client = reqwest::Client::new();

    let res = client.get(format!("http://{addr}/healthz")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), "ok\n");

    let (status, info) = get_json(&client, &handle, "/info").await;
    assert_eq!(status, 200);
    assert!(!info["model"].as_str().unwrap().is_empty());
    assert!(info["cores"].as_u64().unwrap() > 0);
    assert_eq!(info["interval_ms"], 50);
    assert_eq!(info["processes"], true);
    assert!(info["mount"].is_string());
    assert!(info["interfaces"].is_array());

    tokio::time::sleep(Duration::from_millis(300)).await;

    let (status, snap) = get_json(&client, &handle, "/snapshot").await;
    assert_eq!(status, 200);
    let snap: Sample = serde_json::from_value(snap).unwrap();
    assert!(snap.ts > 0 && snap.ram.total > 0 && snap.disk.total > 0);
    assert!(!snap.per_cpu_pct.is_empty());
    assert!(snap.procs.is_none(), "no processes without a detail subscriber");

    let (status, hist) = get_json(&client, &handle, "/history").await;
    assert_eq!(status, 200);
    let hist: Vec<Sample> = serde_json::from_value(hist).unwrap();
    assert!(!hist.is_empty());

    let (status, events) = get_json(&client, &handle, "/events").await;
    assert_eq!((status, events), (200, Value::Array(Vec::new())));
    assert_eq!(get_json(&client, &handle, "/events?range=nope").await.0, 400);

    // lean stream: totals only
    assert_eq!(handle.collector().subscriber_count(), 0);
    let mut lean = client.get(format!("http://{addr}/stream")).send().await.unwrap();
    assert_eq!(lean.status(), 200);
    assert_eq!(lean.headers()["content-type"], "text/event-stream");
    assert_eq!(handle.collector().subscriber_count(), 1);
    let text = read_until(&mut lean, |t| t.contains("data:")).await;
    assert!(text.contains("cpu_pct") && text.contains("\"net\""));
    assert!(!text.contains("per_cpu_pct") && !text.contains("procs"));

    // detail stream: per-core plus top processes once the process sampler ran
    let mut detail = client
        .get(format!("http://{addr}/stream?detail=1"))
        .send()
        .await
        .unwrap();
    assert_eq!(handle.collector().detail_subscriber_count(), 1);
    let text = read_until(&mut detail, |t| t.contains("\"procs\"")).await;
    assert!(text.contains("per_cpu_pct") && text.contains("by_mem"));
    let (_, snap) = get_json(&client, &handle, "/snapshot").await;
    assert!(snap["procs"]["count"].as_u64().unwrap() > 0);

    drop(lean);
    drop(detail);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(handle.collector().subscriber_count(), 0);
    assert_eq!(handle.collector().detail_subscriber_count(), 0);

    handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn history_ranges_return_buckets_with_peaks() {
    let tmp = tempdir().unwrap();
    let mut cfg = test_config(tmp.path().join("metrics.sqlite"));
    cfg.idle_interval = Duration::from_secs(60);
    let handle = MetricsServer::start(cfg).await.expect("start server");
    let store = handle.store();

    let now = chrono::Utc::now().timestamp();
    for i in 0..10 {
        let s = Sample {
            ts: now - (10 - i) * 10,
            cpu_pct: 10.0 + (i as f64) * 2.0,
            cpu_max: 50.0,
            ram: Usage {
                used: 8_000_000_000,
                total: 16_000_000_000,
                pct: 50.0,
            },
            disk: Usage {
                used: 50_000_000_000,
                total: 200_000_000_000,
                pct: 25.0,
            },
            net: NetUsage {
                rx_bps: 100.0,
                rx_max: 900.0,
                ..Default::default()
            },
            ..Default::default()
        };
        store.insert(&s).await.expect("insert sample");
    }

    let client = reqwest::Client::new();
    let (status, rows) = get_json(&client, &handle, "/history?range=10m&step=1m").await;
    assert_eq!(status, 200);
    let rows: Vec<Sample> = serde_json::from_value(rows).unwrap();
    assert!(!rows.is_empty());
    for s in &rows {
        assert!(s.cpu_pct >= 10.0);
        assert_eq!(s.cpu_max, 50.0);
        assert_eq!(s.ram.total, 16_000_000_000);
        assert_eq!(s.disk.total, 200_000_000_000);
        assert_eq!(s.net.rx_max, 900.0);
        assert!(!s.legacy);
    }

    let (status, week) = get_json(&client, &handle, "/history?range=1w").await;
    assert_eq!(status, 200);
    assert!(!week.as_array().unwrap().is_empty());

    assert_eq!(get_json(&client, &handle, "/history?range=invalid").await.0, 400);
    assert_eq!(get_json(&client, &handle, "/history?range=0d").await.0, 400);

    let ev = Event {
        metric: "cpu".into(),
        threshold: 90.0,
        peak: 97.0,
        started_at: now - 30,
        ..Default::default()
    };
    store.open_event(&ev).await.unwrap();
    let (_, events) = get_json(&client, &handle, "/events?range=1h").await;
    assert_eq!(events[0]["metric"], "cpu");
    assert_eq!(events[0]["ended_at"], Value::Null);

    handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn live_samples_are_persisted_and_flushed_on_shutdown() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("metrics.sqlite");
    let mut cfg = test_config(db.clone());
    cfg.persist_interval = Duration::from_secs(3600);
    let handle = MetricsServer::start(cfg).await.expect("start server");
    tokio::time::sleep(Duration::from_millis(300)).await;
    handle.shutdown().await;
    handle.store().close().await;

    let store = MetricsStore::open(&db, Duration::from_secs(3600)).await.unwrap();
    let rows = store
        .query(Duration::from_secs(600), Duration::from_secs(1))
        .await
        .unwrap();
    assert!(!rows.is_empty(), "the partial window is written at shutdown");
    store.close().await;
}

async fn seed_store(path: &Path) {
    let store = MetricsStore::open(path, Duration::from_secs(3600))
        .await
        .expect("open old store");
    for i in 1..=25 {
        let s = Sample {
            ts: 1_700_000_000 + i * 15,
            cpu_pct: 15.5,
            ram: Usage {
                used: 4_000_000_000,
                total: 8_000_000_000,
                pct: 50.0,
            },
            disk: Usage {
                used: 20_000_000_000,
                total: 100_000_000_000,
                pct: 20.0,
            },
            net: NetUsage {
                rx_bps: 10.0,
                ..Default::default()
            },
            ..Default::default()
        };
        store.insert(&s).await.expect("insert into old store");
    }
    let ev = Event {
        metric: "disk".into(),
        threshold: 90.0,
        peak: 95.0,
        started_at: 1_700_000_100,
        ended_at: Some(1_700_000_200),
        ..Default::default()
    };
    store.open_event(&ev).await.unwrap();
    store.close().await;
}

#[tokio::test]
async fn history_import_from_old_metrics_sqlite() {
    let tmp = tempdir().unwrap();
    let old_db_path = tmp.path().join("old_metrics.sqlite");
    let new_db_path = tmp.path().join("new_metrics.sqlite");
    seed_store(&old_db_path).await;

    let new_store = MetricsStore::open(&new_db_path, Duration::from_secs(3600))
        .await
        .expect("open new store");

    assert_eq!(new_store.import_from(&old_db_path).await.unwrap(), 25);
    assert_eq!(
        new_store.import_from(&old_db_path).await.unwrap(),
        25,
        "reimport is idempotent"
    );
    assert_eq!(new_store.import_from(&new_db_path).await.unwrap(), 0, "no self-import");

    let events = new_store
        .query_events(Duration::from_secs(3650 * 86_400), 10)
        .await
        .unwrap();
    assert_eq!(events.len(), 1, "events are imported once");
    new_store.close().await;
}
