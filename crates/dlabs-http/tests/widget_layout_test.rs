//! `PUT /api/widget-layout` validation and reset, ported from `WidgetLayoutControllerTest.php`.

use axum::http::StatusCode;
use serde_json::{Value, json};

async fn spawn_app() -> String {
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let app = dlabs_http::router::create_app(dlabs_http::router::AppState::new().with_db_pool(db.pool().clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
    });
    base_url
}

async fn put_layout(base_url: &str, body: Value) -> (StatusCode, Value) {
    let resp = reqwest::Client::new()
        .put(format!("{base_url}/api/widget-layout"))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    (status, resp.json().await.unwrap())
}

#[tokio::test]
async fn widget_layout_validates_and_resets() {
    let base_url = spawn_app().await;

    // A partial entry is valid and round-trips, `hidden` included.
    let layout = json!({ "metrics:overview": { "col": 17, "row": 1, "hidden": true } });
    let (status, body) = put_layout(&base_url, json!({ "layout": layout })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["layout"], layout);

    let saved: Value = reqwest::Client::new()
        .get(format!("{base_url}/api/widget-layout"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved["layout"], layout);

    // An empty map is a valid reset, and GET reports the empty list.
    let (status, _) = put_layout(&base_url, json!({ "layout": {} })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = put_layout(&base_url, json!({ "layout": [] })).await;
    assert_eq!(status, StatusCode::OK);
    let saved: Value = reqwest::Client::new()
        .get(format!("{base_url}/api/widget-layout"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved["layout"], json!([]));

    // A missing or non-map layout is rejected.
    let (status, body) = put_layout(&base_url, json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["layout"].is_array());

    let (status, body) = put_layout(&base_url, json!({ "layout": "nope" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["layout"].is_array());

    // Per-field bounds and types use the `layout.<key>.<field>` path.
    let (status, body) = put_layout(&base_url, json!({ "layout": { "metrics:overview": { "hidden": "maybe" } } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["layout.metrics:overview.hidden"].is_array());

    let (status, body) = put_layout(&base_url, json!({ "layout": { "metrics:overview": { "col": 24 } } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["layout.metrics:overview.col"].is_array());

    let (status, body) = put_layout(&base_url, json!({ "layout": { "metrics:overview": { "rowSpan": 0 } } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["layout.metrics:overview.rowSpan"].is_array());

    // A rejected payload leaves the stored layout untouched.
    let replaced = json!({ "metrics:overview": { "col": 4 } });
    let (status, _) = put_layout(&base_url, json!({ "layout": replaced })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = put_layout(&base_url, json!({ "layout": { "metrics:overview": { "col": 99 } } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let saved: Value = reqwest::Client::new()
        .get(format!("{base_url}/api/widget-layout"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved["layout"], replaced);
}
