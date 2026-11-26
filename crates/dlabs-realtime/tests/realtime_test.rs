#![allow(clippy::unwrap_used)]

use dlabs_realtime::{sign_channel, RealtimeConfig, RealtimeServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

async fn start_test_server() -> (tokio::task::JoinHandle<()>, RealtimeConfig, std::net::SocketAddr, dlabs_realtime::Broadcaster) {
    let mut config = RealtimeConfig {
        port: 0,
        ..Default::default()
    };

    let server = RealtimeServer::bind(config.clone()).await.unwrap();
    let broadcaster = server.broadcaster();
    let addr = server.local_addr;
    config.port = addr.port();

    let (handle, _, _) = server.spawn();
    (handle, config, addr, broadcaster)
}

#[tokio::test]
async fn test_health_check_endpoint() {
    let (_handle, _config, addr, _) = start_test_server().await;
    let client = reqwest::Client::new();
    let res = client
        .get(format!("http://{addr}/up"))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), 200);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn test_pusher_handshake_ping_pong() {
    let (_handle, config, addr, _) = start_test_server().await;
    let ws_url = format!("ws://{addr}/app/{}?protocol=7", config.app_key);

    let (mut ws_stream, _) = connect_async(&ws_url).await.unwrap();

    // 1. First message must be pusher:connection_established
    let first_msg = ws_stream.next().await.unwrap().unwrap();
    let text = first_msg.into_text().unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["event"], "pusher:connection_established");

    let data_str = parsed["data"].as_str().unwrap();
    let data: Value = serde_json::from_str(data_str).unwrap();
    assert!(data["socket_id"].as_str().unwrap().contains('.'));

    // 2. Client sends ping
    let ping = json!({
        "event": "pusher:ping",
        "data": {},
    });
    ws_stream.send(Message::Text(ping.to_string().into())).await.unwrap();

    // 3. Server responds with pong
    let pong_msg = ws_stream.next().await.unwrap().unwrap();
    let pong_text = pong_msg.into_text().unwrap();
    let pong_parsed: Value = serde_json::from_str(&pong_text).unwrap();
    assert_eq!(pong_parsed["event"], "pusher:pong");
}

#[tokio::test]
async fn test_pusher_subscription_and_broadcast() {
    let (_handle, config, addr, broadcaster) = start_test_server().await;
    let ws_url = format!("ws://{addr}/app/{}?protocol=7", config.app_key);

    let (mut ws_stream, _) = connect_async(&ws_url).await.unwrap();

    // Read connection_established
    let _ = ws_stream.next().await.unwrap().unwrap();

    // Subscribe to public channel "window-layout"
    let sub = json!({
        "event": "pusher:subscribe",
        "data": {
            "channel": "window-layout"
        }
    });
    ws_stream.send(Message::Text(sub.to_string().into())).await.unwrap();

    // Expect subscription_succeeded
    let sub_ack = ws_stream.next().await.unwrap().unwrap();
    let ack_parsed: Value = serde_json::from_str(&sub_ack.into_text().unwrap()).unwrap();
    assert_eq!(ack_parsed["event"], "pusher_internal:subscription_succeeded");
    assert_eq!(ack_parsed["channel"], "window-layout");

    // Broadcast an event
    let event_payload = json!({
        "positions": { "window_1": { "x": 100, "y": 200 } }
    });
    let count = broadcaster
        .broadcast("window-layout", ".window-layout.updated", &event_payload, None)
        .await;
    assert_eq!(count, 1);

    // Read broadcasted event from WS
    let broadcast_msg = ws_stream.next().await.unwrap().unwrap();
    let broadcast_parsed: Value = serde_json::from_str(&broadcast_msg.into_text().unwrap()).unwrap();
    assert_eq!(broadcast_parsed["event"], ".window-layout.updated");
    assert_eq!(broadcast_parsed["channel"], "window-layout");
    assert!(broadcast_parsed["data"].as_str().unwrap().contains("window_1"));
}

#[tokio::test]
async fn test_private_channel_auth() {
    let (_handle, config, addr, _) = start_test_server().await;
    let ws_url = format!("ws://{addr}/app/{}?protocol=7", config.app_key);

    let (mut ws_stream, _) = connect_async(&ws_url).await.unwrap();

    // Read connection_established
    let est = ws_stream.next().await.unwrap().unwrap();
    let est_parsed: Value = serde_json::from_str(&est.into_text().unwrap()).unwrap();
    let data_inner: Value = serde_json::from_str(est_parsed["data"].as_str().unwrap()).unwrap();
    let socket_id = data_inner["socket_id"].as_str().unwrap();

    // 1. Subscribe without auth fails
    let sub_unauth = json!({
        "event": "pusher:subscribe",
        "data": {
            "channel": "private-secure",
            "auth": "invalid_auth"
        }
    });
    ws_stream.send(Message::Text(sub_unauth.to_string().into())).await.unwrap();

    let err_msg = ws_stream.next().await.unwrap().unwrap();
    let err_parsed: Value = serde_json::from_str(&err_msg.into_text().unwrap()).unwrap();
    assert_eq!(err_parsed["event"], "pusher:error");
    assert_eq!(err_parsed["data"]["code"], 4009);

    // 2. Subscribe with valid auth succeeds
    let valid_auth = sign_channel(socket_id, "private-secure", None, &config.app_secret, &config.app_key);
    let sub_valid = json!({
        "event": "pusher:subscribe",
        "data": {
            "channel": "private-secure",
            "auth": valid_auth
        }
    });
    ws_stream.send(Message::Text(sub_valid.to_string().into())).await.unwrap();

    let ok_msg = ws_stream.next().await.unwrap().unwrap();
    let ok_parsed: Value = serde_json::from_str(&ok_msg.into_text().unwrap()).unwrap();
    assert_eq!(ok_parsed["event"], "pusher_internal:subscription_succeeded");
    assert_eq!(ok_parsed["channel"], "private-secure");
}

#[tokio::test]
async fn test_reverb_http_publish_api() {
    let (_handle, config, addr, _) = start_test_server().await;
    let ws_url = format!("ws://{addr}/app/{}?protocol=7", config.app_key);

    let (mut ws_stream, _) = connect_async(&ws_url).await.unwrap();
    let _ = ws_stream.next().await.unwrap().unwrap();

    // Subscribe to test channel
    let sub = json!({
        "event": "pusher:subscribe",
        "data": { "channel": "events-test" }
    });
    ws_stream.send(Message::Text(sub.to_string().into())).await.unwrap();
    let _ = ws_stream.next().await.unwrap().unwrap();

    // POST /apps/{app_id}/events
    let client = reqwest::Client::new();
    let http_payload = json!({
        "name": "notification.received",
        "channel": "events-test",
        "data": "{\"text\":\"Hello via HTTP Reverb API\"}",
    });

    let body = http_payload.to_string();
    let path = format!("/apps/{}/events", config.app_id);
    let params = format!(
        "auth_key={}&auth_timestamp=1700000000&auth_version=1.0&body_md5={}",
        config.app_key,
        dlabs_realtime::md5_hex(body.as_bytes())
    );
    let signature = dlabs_realtime::hmac_sha256_hex(
        config.app_secret.as_bytes(),
        format!("POST\n{path}\n{params}").as_bytes(),
    );

    let unsigned = client
        .post(format!("http://{addr}{path}"))
        .body(body.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(unsigned.status(), 401);

    let res = client
        .post(format!("http://{addr}{path}?{params}&auth_signature={signature}"))
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), 200);

    // Expect event on WebSocket
    let msg = ws_stream.next().await.unwrap().unwrap();
    let msg_parsed: Value = serde_json::from_str(&msg.into_text().unwrap()).unwrap();
    assert_eq!(msg_parsed["event"], "notification.received");
    assert_eq!(msg_parsed["channel"], "events-test");
    assert!(msg_parsed["data"].as_str().unwrap().contains("Hello via HTTP Reverb API"));
}
