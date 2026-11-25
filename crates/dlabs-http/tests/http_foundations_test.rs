#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use axum::Router;
use axum::extract::Extension;
use axum::http::StatusCode;
use axum::routing::{get, post};
use dlabs_http::{
    ApiMessage, ResolvedLocale, ValidationErrorResponse, locale_negotiation_middleware,
    request_id_middleware, verify_browser_origin,
};
use tokio::net::TcpListener;

#[test]
fn test_api_message_and_validation_error_structure() {
    let msg = ApiMessage::new("test.key", "Test message");
    assert_eq!(msg.key, "test.key");
    assert_eq!(msg.message, "Test message");
    assert_eq!(msg.params, serde_json::json!([]));

    let mut errors = HashMap::new();
    errors.insert(
        "title".to_string(),
        vec!["The title field is required.".to_string()],
    );
    let (status, resp) = ValidationErrorResponse::new("Validation failed.", errors);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(resp.message, "Validation failed.");
    assert_eq!(resp.errors["title"][0], "The title field is required.");
}

#[tokio::test]
async fn test_request_id_middleware() {
    let app = Router::new()
        .route("/test", get(|| async { (StatusCode::OK, "ok") }))
        .layer(axum::middleware::from_fn(request_id_middleware));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();

    // 1. Request without X-Request-Id should receive generated UUID
    let resp1 = client
        .get(format!("http://{addr}/test"))
        .send()
        .await
        .unwrap();
    assert!(resp1.headers().contains_key("x-request-id"));
    let generated_id = resp1
        .headers()
        .get("x-request-id")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(!generated_id.is_empty());

    // 2. Request with existing X-Request-Id should echo the same ID
    let resp2 = client
        .get(format!("http://{addr}/test"))
        .header("x-request-id", "custom-req-id-12345")
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp2
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        "custom-req-id-12345"
    );
}

#[tokio::test]
async fn test_locale_negotiation_middleware() {
    let app = Router::new()
        .route(
            "/test",
            get(|Extension(locale): Extension<ResolvedLocale>| async move {
                (StatusCode::OK, locale.0)
            }),
        )
        .layer(axum::middleware::from_fn(locale_negotiation_middleware));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();

    // 1. Default locale: en
    let resp1 = client
        .get(format!("http://{addr}/test"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp1
            .headers()
            .get("content-language")
            .unwrap()
            .to_str()
            .unwrap(),
        "en"
    );

    // 2. Header X-Locale: id
    let resp2 = client
        .get(format!("http://{addr}/test"))
        .header("x-locale", "id")
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp2
            .headers()
            .get("content-language")
            .unwrap()
            .to_str()
            .unwrap(),
        "id"
    );

    // 3. Query param ?locale=id
    let resp3 = client
        .get(format!("http://{addr}/test?locale=id"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp3
            .headers()
            .get("content-language")
            .unwrap()
            .to_str()
            .unwrap(),
        "id"
    );
}

#[tokio::test]
async fn test_origin_guard_middleware_rejections() {
    let app = Router::new()
        .route("/api/test", post(|| async { (StatusCode::OK, "allowed") }))
        .layer(axum::middleware::from_fn(verify_browser_origin));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();

    // 1. Cross-site Sec-Fetch-Site rejected with 403
    let resp_cross = client
        .post(format!("http://{addr}/api/test"))
        .header("sec-fetch-site", "cross-site")
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(resp_cross.status(), StatusCode::FORBIDDEN);
    let json: serde_json::Value = resp_cross.json().await.unwrap();
    assert_eq!(json["key"], "http.cross_site_rejected");

    // 2. Missing marker on mutating request rejected with 403
    let resp_missing = client
        .post(format!("http://{addr}/api/test"))
        .header("content-type", "text/plain")
        .body("raw text")
        .send()
        .await
        .unwrap();
    assert_eq!(resp_missing.status(), StatusCode::FORBIDDEN);
    let json2: serde_json::Value = resp_missing.json().await.unwrap();
    assert_eq!(json2["key"], "http.request_marker_required");

    // 3. Same-origin permitted
    let resp_ok = client
        .post(format!("http://{addr}/api/test"))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(resp_ok.status(), StatusCode::OK);
}
