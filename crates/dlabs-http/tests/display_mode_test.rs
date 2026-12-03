#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup_app() -> Router {
    let temp = tempfile::tempdir().unwrap();
    let temp_path = temp.keep();
    let pool = dlabs_db::DbPool::connect(&temp_path.join("core.sqlite"))
        .await
        .unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let state = dlabs_http::AppState::new()
        .with_workspace_root(temp_path)
        .with_db_pool(pool);
    dlabs_http::create_app(state)
}

async fn send_json(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .uri(uri)
        .method(method)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("x-requested-with", "XMLHttpRequest")
        .header("sec-fetch-site", "same-origin");
    let body = match body {
        Some(v) => Body::from(v.to_string()),
        None => {
            builder = builder.header("content-length", "0");
            Body::empty()
        }
    };
    let resp = app.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

fn sample_window(uid: &str, display: Option<&str>) -> Value {
    let mut win = json!({
        "windowUid": uid,
        "pluginSlug": "DNote",
        "title": "DNote",
        "x": 100,
        "y": 100,
        "width": 640,
        "height": 480,
        "zIndex": 1,
        "minimized": false,
    });
    if let Some(d) = display {
        win.as_object_mut()
            .unwrap()
            .insert("display".to_string(), json!(d));
    }
    win
}

#[tokio::test]
async fn display_save_replaces_only_that_displays_windows() {
    let app = setup_app().await;

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({
            "windows": [
                sample_window("win-one", Some("1")),
                sample_window("win-two", Some("2")),
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({
            "display": "2",
            "windows": [sample_window("win-two-b", None)],
            "activeSpace": "win-two-b",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, layout) = send_json(&app, "GET", "/api/window-layout", None).await;
    assert_eq!(status, StatusCode::OK);

    let windows = layout["windows"].as_array().unwrap();
    let mut uids: Vec<&str> = windows
        .iter()
        .map(|w| w["windowUid"].as_str().unwrap())
        .collect();
    uids.sort_unstable();
    assert_eq!(uids, vec!["win-one", "win-two-b"]);

    let win_one = windows.iter().find(|w| w["windowUid"] == "win-one").unwrap();
    let win_two = windows.iter().find(|w| w["windowUid"] == "win-two-b").unwrap();
    assert_eq!(win_one["display"], "1");
    assert_eq!(win_two["display"], "2");
    assert_eq!(layout["activeSpaces"]["2"], "win-two-b");
}

#[tokio::test]
async fn windows_saved_without_a_display_belong_to_the_first_one() {
    let app = setup_app().await;

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({
            "windows": [sample_window("win-legacy", None)],
            "activeSpace": "win-legacy",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({ "display": "2", "windows": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, layout) = send_json(&app, "GET", "/api/window-layout", None).await;
    assert_eq!(layout["windows"][0]["windowUid"], "win-legacy");
    assert_eq!(layout["activeSpace"], "win-legacy");
    assert_eq!(layout["activeSpaces"]["1"], "win-legacy");

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({ "display": "1", "windows": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, layout) = send_json(&app, "GET", "/api/window-layout", None).await;
    assert_eq!(layout["windows"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn display_must_be_a_number() {
    let app = setup_app().await;

    let (status, body) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({ "display": "../x", "windows": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["display"].is_array());
}

#[tokio::test]
async fn display_mode_defaults_to_mirror_and_can_be_switched() {
    let app = setup_app().await;

    let (status, body) = send_json(&app, "GET", "/api/desktop-preferences/display-mode", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], "mirror");

    let (status, body) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/display-mode",
        Some(json!({ "mode": "extend" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], "extend");

    let (_, body) = send_json(&app, "GET", "/api/desktop-preferences/display-mode", None).await;
    assert_eq!(body["mode"], "extend");

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/display-mode",
        Some(json!({ "mode": "projector" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn display_heartbeat_assigns_desktops_only_in_extend_mode() {
    let app = setup_app().await;

    let (status, body) = send_json(
        &app,
        "POST",
        "/api/displays/heartbeat",
        Some(json!({ "tabId": "tab-a" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], "mirror");
    assert_eq!(body["display"], Value::Null);

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/display-mode",
        Some(json!({ "mode": "extend" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, body) = send_json(
        &app,
        "POST",
        "/api/displays/heartbeat",
        Some(json!({ "tabId": "tab-a" })),
    )
    .await;
    assert_eq!(body["mode"], "extend");
    assert_eq!(body["display"], "1");

    let (_, body) = send_json(
        &app,
        "POST",
        "/api/displays/heartbeat",
        Some(json!({ "tabId": "tab-b" })),
    )
    .await;
    assert_eq!(body["display"], "2");

    let (status, _) = send_json(
        &app,
        "POST",
        "/api/displays/release",
        Some(json!({ "tabId": "tab-b" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, body) = send_json(
        &app,
        "POST",
        "/api/displays/heartbeat",
        Some(json!({ "tabId": "tab-c", "preferred": "2" })),
    )
    .await;
    assert_eq!(body["display"], "2");

    let (status, _) = send_json(
        &app,
        "POST",
        "/api/displays/heartbeat",
        Some(json!({ "tabId": "bad id!" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn window_layout_save_succeeds_even_with_dead_broadcaster_subscriber() {
    let temp = tempfile::tempdir().unwrap();
    let pool = dlabs_db::DbPool::connect(&temp.path().join("core.sqlite"))
        .await
        .unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let rt_state = dlabs_realtime::RealtimeState::new(dlabs_realtime::RealtimeConfig::default());
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    drop(rx); // simulate disconnected/failed subscriber
    rt_state.sessions.write().await.insert(
        "dead-sock".to_string(),
        dlabs_realtime::state::SocketSession {
            socket_id: "dead-sock".to_string(),
            sender: tx,
            channels: Default::default(),
        },
    );
    rt_state.subscribe_channel("dead-sock", "window-layout").await;

    let state = dlabs_http::AppState::new()
        .with_workspace_root(temp.path().to_path_buf())
        .with_db_pool(pool.clone())
        .with_broadcaster(std::sync::Arc::new(dlabs_realtime::Broadcaster::new(rt_state)));
    let app = dlabs_http::create_app(state.clone());

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/window-layout",
        Some(json!({ "windows": [sample_window("win-1", None)] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, layout) = send_json(&app, "GET", "/api/window-layout", None).await;
    assert_eq!(layout["windows"].as_array().unwrap().len(), 1);
    assert_eq!(layout["windows"][0]["windowUid"], "win-1");

    // Removing an uninstalled plugin's windows also persists and survives dead subscribers.
    assert!(
        dlabs_http::preferences::remove_window_layout_entries(&state, &pool, "DNote").await
    );
    let (_, after_remove) = send_json(&app, "GET", "/api/window-layout", None).await;
    assert_eq!(after_remove["windows"].as_array().unwrap().len(), 0);
}
