#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup_app() -> (Router, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let pool = dlabs_db::DbPool::connect(&temp.path().join("core.sqlite"))
        .await
        .unwrap();
    dlabs_db::migrate(&pool).await.unwrap();

    let config = Arc::new(dlabs_config::Config::for_data_dir(temp.path().to_path_buf()));
    let state = dlabs_http::AppState::new()
        .with_config(config)
        .with_workspace_root(temp.path().to_path_buf())
        .with_db_pool(pool);
    (dlabs_http::create_app(state), temp)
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

fn multipart_image(filename: &str, content_type: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----dlabs-test-boundary-789";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"image\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[tokio::test]
async fn glass_preferences_default_update_validate_and_reset() {
    let (app, _tmp) = setup_app().await;

    let (status, body) = send_json(&app, "GET", "/api/desktop-preferences/glass", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["glass"], Value::Null);

    let (status, body) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/glass",
        Some(json!({ "opacity": 0.345, "blur": 12.34 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["glass"]["opacity"], 0.35);
    assert_eq!(body["glass"]["blur"], 12.3);

    let (status, _) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/glass",
        Some(json!({ "opacity": 1.5, "blur": 12 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, body) = send_json(
        &app,
        "PUT",
        "/api/desktop-preferences/glass",
        Some(json!({ "reset": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["glass"], Value::Null);
}

#[tokio::test]
async fn background_upload_stores_replaces_and_enforces_size_and_type() {
    let (app, _tmp) = setup_app().await;

    let (status, bg_info) = send_json(&app, "GET", "/api/desktop-preferences/background", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bg_info["max_upload_bytes"], 20_480 * 1024);

    // Valid PNG upload
    let (ctype, body) = multipart_image("wall.png", "image/png", b"\x89PNG\r\n\x1a\npayload");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/desktop-preferences/background/upload")
                .method("POST")
                .header("host", "localhost")
                .header("content-type", ctype)
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let uploaded: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let url = uploaded["background"]["full"].as_str().unwrap().to_string();
    assert!(url.starts_with("/api/desktop-preferences/background/file/"));
    assert!(url.ends_with(".png"));

    // Uploaded file is served with immutable cache header
    let file_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&url)
                .method("GET")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(file_resp.status(), StatusCode::OK);
    assert_eq!(
        file_resp.headers().get("cache-control").and_then(|v| v.to_str().ok()),
        Some("private, max-age=31536000, immutable")
    );
    let bytes = file_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&bytes[..], b"\x89PNG\r\n\x1a\npayload");

    // Non-image rejected with 422
    let (ctype, bad_body) = multipart_image("notes.txt", "text/plain", b"hello");
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/desktop-preferences/background/upload")
                .method("POST")
                .header("host", "localhost")
                .header("content-type", ctype)
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(bad_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Oversize image (> 20MB) rejected with 413
    let too_big = vec![b'a'; 20_480 * 1024 + 1];
    let (ctype, big_body) = multipart_image("huge.jpg", "image/jpeg", &too_big);
    let big_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/desktop-preferences/background/upload")
                .method("POST")
                .header("host", "localhost")
                .header("content-type", ctype)
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(big_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(big_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
