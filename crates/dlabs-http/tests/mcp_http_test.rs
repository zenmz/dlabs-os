#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use dlabs_db::DbPool;
use dlabs_http::{AppState, create_app};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "mcp-test-token";

struct Harness {
    app: axum::Router,
    pool: DbPool,
    _tmp: tempfile::TempDir,
}

async fn harness() -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let pool = DbPool::connect(tmp.path().join("db.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    let mut config = dlabs_config::Config::for_data_dir(tmp.path().to_path_buf());
    config.secrets.mcp_token = Some(TOKEN.to_string());
    let state = AppState::new()
        .with_config(Arc::new(config))
        .with_db_pool(pool.clone())
        .with_workspace_root(tmp.path().to_path_buf());
    Harness { app: create_app(state), pool, _tmp: tmp }
}

fn rpc(id: i64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

async fn post(app: &axum::Router, token: Option<&str>, peer: [u8; 4], body: &Value) -> (StatusCode, Value) {
    let mut req = Request::post("/mcp/dlabs").header("content-type", "application/json");
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let mut req = req.body(Body::from(body.to_string())).unwrap();
    req.extensions_mut().insert(ConnectInfo(SocketAddr::from((peer, 40000))));
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

#[tokio::test]
async fn initialize_and_tools_list_need_the_token() {
    let h = harness().await;

    let (status, body) = post(&h.app, None, LOOPBACK, &rpc(1, "initialize", json!({}))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "Unauthorized");
    let (status, _) = post(&h.app, Some("wrong"), LOOPBACK, &rpc(1, "initialize", json!({}))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) =
        post(&h.app, Some(TOKEN), LOOPBACK, &rpc(1, "initialize", json!({ "protocolVersion": "2025-03-26" }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["serverInfo"]["name"], "DLabsOS");
    assert_eq!(body["result"]["protocolVersion"], "2025-03-26");

    let (status, body) = post(&h.app, Some(TOKEN), LOOPBACK, &rpc(2, "tools/list", json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = body["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names.len(), 31, "27 core tools, get_desktop_context, and 3 metrics tools: {names:?}");
    assert!(names.contains(&"task.create") && names.contains(&"metrics.snapshot"));
}

#[tokio::test]
async fn a_remote_peer_is_refused_even_with_the_token() {
    let h = harness().await;
    let (status, _) = post(&h.app, Some(TOKEN), [192, 168, 1, 20], &rpc(1, "tools/list", json!({}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn task_tools_persist_in_the_core_database() {
    let h = harness().await;
    let call = |id: i64, name: &str, arguments: Value| rpc(id, "tools/call", json!({ "name": name, "arguments": arguments }));

    let (_, body) = post(&h.app, Some(TOKEN), LOOPBACK, &call(1, "task.create", json!({ "title": "Review spec", "priority": "high" }))).await;
    assert_eq!(body["result"]["isError"], false, "{body}");
    let created: Value = serde_json::from_str(body["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let id = created["task"]["id"].as_i64().unwrap();
    assert_eq!(created["message"], format!("Task \"Review spec\" created (ID: {id})."));

    let (_, body) = post(&h.app, Some(TOKEN), LOOPBACK, &call(2, "task.update", json!({ "id": id, "status": "done" }))).await;
    assert_eq!(body["result"]["isError"], false, "{body}");

    let (status, completed): (String, Option<String>) =
        sqlx::query_as("SELECT status, completed_at FROM workspace_tasks WHERE id = ?").bind(id).fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(status, "done");
    assert!(completed.is_some());

    let (_, body) = post(&h.app, Some(TOKEN), LOOPBACK, &call(3, "task.list", json!({ "status": "done" }))).await;
    let listed: Value = serde_json::from_str(body["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(listed["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(listed["summary"]["done"], 1);

    let (_, body) = post(&h.app, Some(TOKEN), LOOPBACK, &call(4, "desktop.set_theme", json!({ "theme": "dark" }))).await;
    assert_eq!(body["result"]["isError"], false, "{body}");
    let theme: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'desktop_theme'").fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&theme).unwrap(), "dark");
}

async fn panel(app: &axum::Router, method: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri("/api/plugins/dsystem/mcp")
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_dsystem_panel_lists_the_registry_and_persists_switches_the_server_honours() {
    let h = harness().await;

    let (status, body) = panel(&h.app, "GET", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["globalEnabled"], true);
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 31);
    let theme = tools.iter().find(|t| t["name"] == "desktop.set_theme").unwrap();
    assert_eq!(theme["group"], "core");
    assert_eq!(theme["title"], "Set Theme");
    assert_eq!(theme["enabled"], true);
    assert!(theme["inputSchema"].is_object());
    assert_eq!(tools.iter().find(|t| t["name"] == "metrics.snapshot").unwrap()["group"], "metrics");
    assert_eq!(body["clients"]["hasToken"], true);
    assert!(body["clients"]["snippets"]["claudeCode"].as_str().unwrap().contains(&format!("Bearer {TOKEN}")));
    assert!(body["clients"]["snippets"]["antigravity"].as_str().unwrap().starts_with("agy mcp add --header \"Authorization: Bearer "));

    let (status, body) = panel(&h.app, "PUT", Some(json!({ "tool": "desktop.set_theme", "enabled": false }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tools"].as_array().unwrap().iter().find(|t| t["name"] == "desktop.set_theme").unwrap()["enabled"], false);
    let stored: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'mcp_tool_toggles'").fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&stored).unwrap(), json!({ "enabled": true, "disabled": ["desktop.set_theme"] }));

    let (_, list) = post(&h.app, Some(TOKEN), LOOPBACK, &rpc(1, "tools/list", json!({}))).await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 30);
    let call = rpc(2, "tools/call", json!({ "name": "desktop.set_theme", "arguments": { "theme": "dark" } }));
    let (_, body) = post(&h.app, Some(TOKEN), LOOPBACK, &call).await;
    assert_eq!(body["error"]["message"], "Tool [desktop.set_theme] not found.");

    let (status, _) = panel(&h.app, "PUT", Some(json!({ "globalEnabled": "maybe" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, body) = panel(&h.app, "PUT", Some(json!({ "globalEnabled": false }))).await;
    assert_eq!(body["globalEnabled"], false);
    let (_, list) = post(&h.app, Some(TOKEN), LOOPBACK, &rpc(3, "tools/list", json!({}))).await;
    assert!(list["result"]["tools"].as_array().unwrap().is_empty());
}
