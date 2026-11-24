#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_metrics::{MetricsConfig, MetricsServer, Sample, Usage};
use std::path::PathBuf;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

#[tokio::test]
async fn test_metrics_server_endpoints_and_sse_streaming() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("metrics.sqlite");

    let config = MetricsConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        interval: Duration::from_millis(50), // fast interval for testing
        idle_interval: Duration::from_millis(500),
        history_size: 10,
        mountpoint: PathBuf::from("/"),
        db_path,
        persist_interval: Duration::from_millis(100),
        retention: Duration::from_secs(3600),
        allow_origin: "*".to_string(),
    };

    let handle = MetricsServer::start(config).await.expect("start server");
    let local_addr = handle.local_addr();
    let client = reqwest::Client::new();

    // 1. GET /healthz
    let res = client
        .get(format!("http://{local_addr}/healthz"))
        .send()
        .await
        .expect("get healthz");
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), "ok\n");

    // 2. GET /info
    let info_res = client
        .get(format!("http://{local_addr}/info"))
        .send()
        .await
        .expect("get info");
    assert_eq!(info_res.status(), 200);
    let info_json: serde_json::Value = info_res.json().await.unwrap();
    assert!(!info_json["model"].as_str().unwrap().is_empty());
    assert!(info_json["cores"].as_u64().unwrap() > 0);

    // Wait a brief tick for the first sample
    tokio::time::sleep(Duration::from_millis(600)).await;

    // 3. GET /snapshot
    let snap_res = client
        .get(format!("http://{local_addr}/snapshot"))
        .send()
        .await
        .expect("get snapshot");
    assert_eq!(snap_res.status(), 200);
    let snap: Sample = snap_res.json().await.unwrap();
    assert!(snap.ts > 0);
    assert!(snap.ram.total > 0);
    assert!(snap.disk.total > 0);
    assert!(snap.per_cpu_pct.is_some());

    // 4. GET /history (ring buffer)
    let hist_res = client
        .get(format!("http://{local_addr}/history"))
        .send()
        .await
        .expect("get history");
    assert_eq!(hist_res.status(), 200);
    let hist: Vec<Sample> = hist_res.json().await.unwrap();
    assert!(!hist.is_empty());

    // 5. GET /stream (SSE)
    assert_eq!(handle.collector().subscriber_count(), 0);

    let mut stream_res = client
        .get(format!("http://{local_addr}/stream"))
        .send()
        .await
        .expect("connect stream");
    assert_eq!(stream_res.status(), 200);
    assert_eq!(
        stream_res
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap(),
        "text/event-stream"
    );

    // Active subscriber count incremented to 1
    assert_eq!(handle.collector().subscriber_count(), 1);

    // Read SSE body chunks
    let first_chunk = timeout(Duration::from_secs(2), stream_res.chunk())
        .await
        .expect("timed out waiting for sse frame")
        .expect("chunk error")
        .expect("no chunk received");
    let text = String::from_utf8_lossy(&first_chunk);
    assert!(text.contains("data:"));
    assert!(text.contains("cpu_pct"));

    // Drop response to verify subscriber count decrements
    drop(stream_res);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(handle.collector().subscriber_count(), 0);

    handle.shutdown().await;
}

#[tokio::test]
async fn test_metrics_store_persistence_and_downsampled_query() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("metrics.sqlite");

    let config = MetricsConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        interval: Duration::from_millis(100),
        idle_interval: Duration::from_secs(60),
        history_size: 50,
        mountpoint: PathBuf::from("/"),
        db_path,
        persist_interval: Duration::from_millis(100),
        retention: Duration::from_secs(3600),
        allow_origin: "*".to_string(),
    };

    let handle = MetricsServer::start(config).await.expect("start server");
    let local_addr = handle.local_addr();
    let store = handle.store();

    let now = chrono::Utc::now().timestamp();
    // Insert synthetic historical samples in 10-second steps
    for i in 0..10 {
        let s = Sample {
            ts: now - (10 - i) * 10,
            cpu_pct: 10.0 + (i as f64) * 2.0,
            per_cpu_pct: None,
            ram: Usage {
                used: 8_000_000_000,
                total: 16_000_000_000,
                pct: 50.0,
            },
            swap: Usage::default(),
            disk: Usage {
                used: 50_000_000_000,
                total: 200_000_000_000,
                pct: 25.0,
            },
        };
        store.insert(&s).await.expect("insert sample");
    }

    let client = reqwest::Client::new();

    // Query with range and step
    let query_res = client
        .get(format!("http://{local_addr}/history?range=10m&step=1m"))
        .send()
        .await
        .expect("query history");
    assert_eq!(query_res.status(), 200);
    let samples: Vec<Sample> = query_res.json().await.unwrap();
    assert!(!samples.is_empty());
    for s in &samples {
        assert!(s.cpu_pct >= 10.0);
        assert_eq!(s.ram.total, 16_000_000_000);
        assert_eq!(s.disk.total, 200_000_000_000);
    }

    // Invalid range should return 400 Bad Request
    let bad_res = client
        .get(format!("http://{local_addr}/history?range=invalid_range"))
        .send()
        .await
        .expect("bad query");
    assert_eq!(bad_res.status(), 400);

    handle.shutdown().await;
}

#[tokio::test]
async fn test_history_import_from_old_metrics_sqlite() {
    let tmp = tempdir().unwrap();
    let old_db_path = tmp.path().join("old_metrics.sqlite");
    let new_db_path = tmp.path().join("new_metrics.sqlite");

    // 1. Create old database with legacy schema
    let old_store = dlabs_metrics::MetricsStore::open(&old_db_path, Duration::from_secs(3600))
        .await
        .expect("open old store");

    for i in 1..=25 {
        let s = Sample {
            ts: 1_700_000_000 + i * 15,
            cpu_pct: 15.5,
            per_cpu_pct: None,
            ram: Usage {
                used: 4_000_000_000,
                total: 8_000_000_000,
                pct: 50.0,
            },
            swap: Usage::default(),
            disk: Usage {
                used: 20_000_000_000,
                total: 100_000_000_000,
                pct: 20.0,
            },
        };
        old_store.insert(&s).await.expect("insert into old store");
    }

    // 2. Open new store and import from old database
    let new_store = dlabs_metrics::MetricsStore::open(&new_db_path, Duration::from_secs(3600))
        .await
        .expect("open new store");

    let imported = new_store
        .import_from(&old_db_path)
        .await
        .expect("import from old db");
    assert_eq!(imported, 25);

    // 3. Second import should be idempotent (0 new records or 25 ignored)
    let reimport = new_store
        .import_from(&old_db_path)
        .await
        .expect("reimport should succeed");
    assert_eq!(reimport, 25);

    // 4. Test actual repo database import if present
    let repo_old_db = PathBuf::from("storage/daemons/metrics/metrics.sqlite");
    if repo_old_db.exists() {
        let repo_imported = new_store
            .import_from(&repo_old_db)
            .await
            .expect("import existing repo metrics.sqlite");
        assert!(repo_imported > 0);
    }
}
