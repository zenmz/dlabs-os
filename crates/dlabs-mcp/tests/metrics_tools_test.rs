#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use dlabs_mcp::{register_metrics_tools, ToolRegistry, METRICS_PACKAGE};

mod common;
use serde_json::{json, Value};

type Seen = Arc<Mutex<Vec<String>>>;

fn record(seen: &Seen, path: &str, query: Option<String>) {
    let url = match query {
        Some(q) => format!("{path}?{q}"),
        None => path.to_string(),
    };
    seen.lock().unwrap().push(url);
}

/// Fake metricsd; `snapshot_status` selects the /snapshot reply.
async fn fake_daemon(snapshot_status: StatusCode) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let app = Router::new()
        .route(
            "/snapshot",
            get(move || async move {
                if snapshot_status == StatusCode::OK {
                    (StatusCode::OK, Json(json!({ "cpu_pct": 12.5, "net": { "rx_bps": 2048 } })))
                } else {
                    (snapshot_status, Json(Value::Null))
                }
            }),
        )
        .route(
            "/history",
            get(|State(seen): State<Seen>, RawQuery(q): RawQuery| async move {
                record(&seen, "/history", q);
                Json(json!([{ "ts": 1, "cpu_pct": 3 }]))
            }),
        )
        .route(
            "/events",
            get(|State(seen): State<Seen>, RawQuery(q): RawQuery| async move {
                record(&seen, "/events", q);
                Json(json!([{ "metric": "cpu", "peak": 97, "ended_at": null }]))
            }),
        )
        .with_state(Arc::clone(&seen));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    // a trailing slash proves the base is normalized like rtrim($base, '/')
    (format!("http://{addr}/"), seen)
}

async fn call(registry: &ToolRegistry, name: &str, args: Value) -> (bool, String) {
    let res = registry.call_tool(name, &common::untracked(&common::FakeBackend::shared()), &args, &dlabs_mcp::McpToggles::default())
        .await
        .expect("tool exists");
    (res.is_error, res.content[0].text.clone())
}

fn registry_for(base: &str) -> ToolRegistry {
    let registry = ToolRegistry::new();
    register_metrics_tools(&registry, base);
    registry
}

#[tokio::test]
async fn tools_are_read_only_and_owned_by_the_metrics_package() {
    let registry = registry_for("http://127.0.0.1:1");
    let names: Vec<String> = registry.offered_tools(&dlabs_mcp::McpToggles::default(), true).into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["metrics.events", "metrics.history", "metrics.snapshot"]);

    registry.unregister_package_tools(METRICS_PACKAGE);
    assert!(registry.offered_tools(&dlabs_mcp::McpToggles::default(), false).is_empty());
}

#[tokio::test]
async fn snapshot_reads_the_configured_daemon() {
    let (base, _) = fake_daemon(StatusCode::OK).await;
    let (is_error, text) = call(&registry_for(&base), "metrics.snapshot", json!({})).await;
    assert!(!is_error);
    assert!(text.contains("\"rx_bps\":2048"), "{text}");
}

#[tokio::test]
async fn snapshot_explains_a_daemon_without_samples() {
    let (base, _) = fake_daemon(StatusCode::SERVICE_UNAVAILABLE).await;
    let (is_error, text) = call(&registry_for(&base), "metrics.snapshot", json!({})).await;
    assert!(is_error);
    assert!(text.contains("no sample yet"), "{text}");
}

#[tokio::test]
async fn history_forwards_range_and_step_only_when_given() {
    let (base, seen) = fake_daemon(StatusCode::OK).await;
    let registry = registry_for(&base);
    call(&registry, "metrics.history", json!({ "range": "7d", "step": "" })).await;
    call(&registry, "metrics.history", json!({})).await;
    let (_, text) = call(&registry, "metrics.history", json!({ "range": "24h", "step": "5m" })).await;
    assert!(text.contains("\"cpu_pct\":3"));
    assert_eq!(
        *seen.lock().unwrap(),
        ["/history?range=7d", "/history", "/history?range=24h&step=5m"]
    );
}

#[tokio::test]
async fn events_default_to_the_daemon_window_and_pass_range() {
    let (base, seen) = fake_daemon(StatusCode::OK).await;
    let registry = registry_for(&base);
    let (is_error, text) = call(&registry, "metrics.events", json!({})).await;
    assert!(!is_error);
    assert!(text.contains("\"metric\":\"cpu\""), "{text}");
    call(&registry, "metrics.events", json!({ "range": "24h" })).await;
    assert_eq!(*seen.lock().unwrap(), ["/events", "/events?range=24h"]);
}

#[tokio::test]
async fn unreachable_daemon_is_reported_not_thrown() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let registry = registry_for(&format!("http://{addr}"));
    for tool in ["metrics.snapshot", "metrics.history", "metrics.events"] {
        let (is_error, text) = call(&registry, tool, json!({})).await;
        assert!(is_error);
        assert!(text.contains("Cannot reach the metricsd daemon"), "{tool}: {text}");
    }
}
