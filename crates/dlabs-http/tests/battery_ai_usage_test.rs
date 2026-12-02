#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn setup_app() -> (axum::Router, dlabs_db::DbPool, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let pool = dlabs_db::DbPool::connect(&temp.path().join("core.sqlite"))
        .await
        .unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    let state = dlabs_http::AppState::new()
        .with_workspace_root(temp.path().to_path_buf())
        .with_db_pool(pool.clone());
    (dlabs_http::create_app(state), pool, temp)
}

async fn get_json(app: axum::Router, uri: &str) -> (StatusCode, Value) {
    let req = Request::builder()
        .uri(uri)
        .method("GET")
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    (status, val)
}

#[tokio::test]
async fn battery_route_returns_normalized_snapshot_and_supports_refresh() {
    let (app, _pool, _temp) = setup_app().await;

    let (status, first) = get_json(app.clone(), "/api/battery").await;
    assert_eq!(status, StatusCode::OK);
    let obj = first.as_object().unwrap();
    for key in [
        "present",
        "percent",
        "state",
        "plugged",
        "battery_w",
        "charge_w",
        "discharge_w",
        "adapter_rated_w",
        "adapter_in_w",
        "system_load_w",
        "minutes_to_full",
        "minutes_to_empty",
        "health_percent",
        "cycle_count",
        "source",
        "updated_at",
    ] {
        assert!(obj.contains_key(key), "missing key {key} in /api/battery response");
    }
    assert!(obj["present"].is_boolean());
    assert!(obj["updated_at"].is_string());

    let (status2, cached) = get_json(app.clone(), "/api/battery?refresh=0").await;
    assert_eq!(status2, StatusCode::OK);
    assert_eq!(cached["updated_at"], first["updated_at"]);

    let (status3, refreshed) = get_json(app, "/api/battery?refresh=1").await;
    assert_eq!(status3, StatusCode::OK);
    assert!(refreshed["updated_at"].is_string());
}

#[tokio::test]
async fn ai_usage_route_returns_fixed_providers_and_respects_package_setting() {
    let (app, pool, _temp) = setup_app().await;

    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?)")
        .bind("pkg:ai-usage:providers")
        .bind(json!([]).to_string())
        .execute(pool.inner())
        .await
        .unwrap();

    let (status, body) = get_json(app.clone(), "/api/ai-usage").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["updated_at"].is_string());

    let providers = body["providers"].as_array().unwrap();
    let ids: Vec<&str> = providers
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    let labels: Vec<&str> = providers
        .iter()
        .map(|p| p["label"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["claude", "codex", "antigravity", "opencode"]);
    assert_eq!(
        labels,
        vec!["Claude Code", "Codex", "Antigravity", "OpenCode"]
    );
    for provider in providers {
        assert_eq!(provider["enabled"], false);
        assert_eq!(provider["status"], "disabled");
        assert_eq!(provider["limits"], json!([]));
        assert_eq!(provider["error"], Value::Null);
    }

    // Unknown provider ID selects nothing real while exercising refresh=true + cache bypass
    sqlx::query("UPDATE settings SET value = ? WHERE key = ?")
        .bind(json!(["nonexistent"]).to_string())
        .bind("pkg:ai-usage:providers")
        .execute(pool.inner())
        .await
        .unwrap();

    let (status2, refreshed) = get_json(app, "/api/ai-usage?refresh=true").await;
    assert_eq!(status2, StatusCode::OK);
    let providers2 = refreshed["providers"].as_array().unwrap();
    assert_eq!(providers2.len(), 4);
    for provider in providers2 {
        assert_eq!(provider["status"], "disabled");
    }
}
