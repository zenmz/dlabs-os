#![allow(clippy::unwrap_used)]

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::{self, HeaderMap};
use axum::response::Response;
use axum::routing::{get, post};
use dlabs_legacy::forwarder::LegacyForwarder;
use http_body_util::BodyExt;
use std::net::SocketAddr;
use std::time::Instant;
use tokio::net::TcpListener;

async fn spawn_mock_upstream() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route(
            "/echo-headers",
            get(|headers: HeaderMap| async move {
                let mut map = serde_json::Map::new();
                for (name, val) in &headers {
                    if let Ok(v) = val.to_str() {
                        map.insert(
                            name.as_str().to_string(),
                            serde_json::Value::String(v.to_string()),
                        );
                    }
                }
                axum::Json(serde_json::Value::Object(map))
            }),
        )
        .route(
            "/stream-sse",
            get(|| async {
                let (tx, rx) = tokio::sync::mpsc::channel::<
                    Result<axum::body::Bytes, std::convert::Infallible>,
                >(4);
                tokio::spawn(async move {
                    let _ = tx
                        .send(Ok(axum::body::Bytes::from("data: event-1\n\n")))
                        .await;
                    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                    let _ = tx
                        .send(Ok(axum::body::Bytes::from("data: event-2\n\n")))
                        .await;
                });

                let stream = futures_util::stream::unfold(rx, |mut rx| async move {
                    let item = rx.recv().await?;
                    Some((item, rx))
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "text/event-stream")
                    .header(header::CACHE_CONTROL, "no-cache")
                    .body(Body::from_stream(stream))
                    .unwrap()
            }),
        )
        .route(
            "/upload-stream",
            post(|mut req: Request| async move {
                let mut total_bytes = 0usize;
                let body = req.body_mut();
                while let Some(frame_res) = body.frame().await {
                    if let Ok(frame) = frame_res
                        && let Some(data) = frame.data_ref()
                    {
                        total_bytes += data.len();
                    }
                }

                let res = serde_json::json!({
                    "received_bytes": total_bytes
                });
                axum::Json(res)
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    (addr, handle)
}

#[tokio::test]
async fn test_forwarder_preserves_host_origin_and_strips_hop_by_hop() {
    let (upstream_addr, _handle) = spawn_mock_upstream().await;
    let forwarder = LegacyForwarder::new(upstream_addr.port());

    let req = Request::builder()
        .method("GET")
        .uri("http://127.0.0.1:5758/echo-headers")
        .header(header::HOST, "127.0.0.1:5758")
        .header(header::ORIGIN, "http://127.0.0.1:5758")
        .header("x-custom-test", "dlabs-custom-header")
        .header(header::CONNECTION, "keep-alive, x-custom-hop")
        .header("x-custom-hop", "should-be-stripped")
        .header(header::TRANSFER_ENCODING, "chunked")
        .body(Body::empty())
        .unwrap();

    let client_ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let resp = forwarder.forward(req, Some(client_ip)).await;

    assert_eq!(resp.status(), StatusCode::OK);

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let headers_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    // Preserved unchanged
    assert_eq!(headers_json["host"], "127.0.0.1:5758");
    assert_eq!(headers_json["origin"], "http://127.0.0.1:5758");
    assert_eq!(headers_json["x-custom-test"], "dlabs-custom-header");

    // Injected forwarded headers
    assert_eq!(headers_json["x-forwarded-for"], "127.0.0.1");
    assert_eq!(headers_json["x-forwarded-proto"], "http");
    assert_eq!(headers_json["x-forwarded-host"], "127.0.0.1:5758");

    // Hop-by-hop stripped
    assert!(headers_json.get("connection").is_none());
    assert!(headers_json.get("keep-alive").is_none());
    assert!(headers_json.get("transfer-encoding").is_none());
    assert!(headers_json.get("x-custom-hop").is_none());
}

#[tokio::test]
async fn test_forwarder_sse_streaming_arrives_event_by_event() {
    let (upstream_addr, _handle) = spawn_mock_upstream().await;
    let forwarder = LegacyForwarder::new(upstream_addr.port());

    let req = Request::builder()
        .method("GET")
        .uri("http://127.0.0.1:5758/stream-sse")
        .header(header::ACCEPT, "text/event-stream")
        .body(Body::empty())
        .unwrap();

    let start = Instant::now();
    let resp = forwarder.forward(req, None).await;

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/event-stream"
    );

    let mut body = resp.into_body();

    // Read first event frame
    let first_frame = body.frame().await.unwrap().unwrap();
    let first_text = String::from_utf8(first_frame.into_data().unwrap().to_vec()).unwrap();
    assert_eq!(first_text, "data: event-1\n\n");
    let first_arrival = start.elapsed();

    // The first event must arrive almost immediately (< 50ms)
    assert!(
        first_arrival.as_millis() < 80,
        "First SSE chunk arrived after {first_arrival:?}, expected immediate streaming"
    );

    // Read second event frame (delayed by 100ms on upstream)
    let second_frame = body.frame().await.unwrap().unwrap();
    let second_text = String::from_utf8(second_frame.into_data().unwrap().to_vec()).unwrap();
    assert_eq!(second_text, "data: event-2\n\n");
    let second_arrival = start.elapsed();

    assert!(
        second_arrival.as_millis() >= 90,
        "Second SSE chunk arrived too fast: {second_arrival:?}"
    );
}

#[tokio::test]
async fn test_forwarder_10mb_upload_streaming() {
    let (upstream_addr, _handle) = spawn_mock_upstream().await;
    let forwarder = LegacyForwarder::new(upstream_addr.port());

    const CHUNK_SIZE: usize = 1024 * 1024; // 1 MB
    const CHUNK_COUNT: usize = 10; // 10 chunks = 10 MB

    let (tx, rx) =
        tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::convert::Infallible>>(2);
    tokio::spawn(async move {
        let chunk = axum::body::Bytes::from(vec![42u8; CHUNK_SIZE]);
        for _ in 0..CHUNK_COUNT {
            let _ = tx.send(Ok(chunk.clone())).await;
        }
    });

    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        let item = rx.recv().await?;
        Some((item, rx))
    });
    let req = Request::builder()
        .method("POST")
        .uri("http://127.0.0.1:5758/upload-stream")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from_stream(stream))
        .unwrap();

    let resp = forwarder.forward(req, None).await;
    assert_eq!(resp.status(), StatusCode::OK);

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    assert_eq!(json["received_bytes"], (CHUNK_SIZE * CHUNK_COUNT) as u64);
}

#[tokio::test]
async fn test_forwarder_upstream_down_returns_502_api_message() {
    // Pick an unused port by binding to 127.0.0.1:0 and immediately dropping
    let unused_port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let forwarder = LegacyForwarder::new(unused_port);

    let req = Request::builder()
        .method("GET")
        .uri("http://127.0.0.1:5758/api/window-layout")
        .body(Body::empty())
        .unwrap();

    let resp = forwarder.forward(req, None).await;

    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    assert_eq!(json["message"], "Legacy backend unavailable");
    assert_eq!(json["key"], "core.legacy_unavailable");
    assert_eq!(json["params"], serde_json::json!({}));
}

#[tokio::test]
async fn test_forwarder_rejects_websocket_upgrade() {
    let forwarder = LegacyForwarder::new(5760);

    let req = Request::builder()
        .method("GET")
        .uri("http://127.0.0.1:5758/app/reverb-key")
        .header(header::UPGRADE, "websocket")
        .header(header::CONNECTION, "Upgrade")
        .body(Body::empty())
        .unwrap();

    let resp = forwarder.forward(req, None).await;

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );

    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    assert_eq!(
        json["message"],
        "WebSocket upgrades are not proxied. Reverb listens on its own port."
    );
    assert_eq!(json["key"], "core.websocket_not_proxied");
}
