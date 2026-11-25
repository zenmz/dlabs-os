#![allow(clippy::unwrap_used, clippy::expect_used, clippy::field_reassign_with_default)]

use dlabs_pty::{start_pty_server, PtyConfig};
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use std::time::Duration;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

async fn spawn_test_server(max_sessions: usize) -> (SocketAddr, String, dlabs_pty::PtyHandle) {
    let mut cfg = PtyConfig::default();
    cfg.addr = SocketAddr::from(([127, 0, 0, 1], 0)); // ephemeral port
    cfg.token = "test_pty_secret_token_1234567890".to_string();
    cfg.allow_origin = "http://localhost:5758,http://127.0.0.1:5758".to_string();
    cfg.tmux = "off".to_string(); // test direct pty
    cfg.max_sessions = max_sessions;

    let handle = start_pty_server(cfg).await.expect("start pty server");
    let addr = handle.addr();
    let token = handle.token().to_string();
    (addr, token, handle)
}

#[tokio::test]
async fn test_healthz() {
    let (addr, _, handle) = spawn_test_server(50).await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .expect("get healthz");

    assert_eq!(resp.status(), 200);
    let text = resp.text().await.expect("read body");
    assert_eq!(text, "ok");

    handle.shutdown().await;
}

#[tokio::test]
async fn test_token_auth_and_origin_allowlist() {
    let (addr, token, handle) = spawn_test_server(50).await;
    let client = reqwest::Client::new();

    // 1. Missing token
    let resp = client
        .get(format!("http://{addr}/sessions"))
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);

    // 2. Invalid token
    let resp = client
        .get(format!("http://{addr}/sessions?token=badtoken"))
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);

    // 3. Disallowed origin
    let resp = client
        .get(format!("http://{addr}/sessions?token={token}"))
        .header("Origin", "http://malicious.site")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 403);

    // 4. Allowed origin and valid token
    let resp = client
        .get(format!("http://{addr}/sessions?token={token}"))
        .header("Origin", "http://localhost:5758")
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json");
    assert!(body.get("sessions").is_some());

    handle.shutdown().await;
}

#[tokio::test]
async fn test_websocket_terminal_session_and_scrollback_replay() {
    let (addr, token, handle) = spawn_test_server(50).await;

    let ws_url = format!("ws://{addr}/ws?session=test-sess-1&token={token}&cols=80&rows=24");
    let mut req = ws_url.clone().into_client_request().expect("request");
    req.headers_mut().insert(
        "Origin",
        "http://localhost:5758".parse().expect("valid header"),
    );

    let (mut ws_stream, _) = connect_async(req).await.expect("ws connect");

    // Send input keystrokes: echo PTY_ALIVE_TEST\n
    let input_msg = serde_json::json!({
        "type": "input",
        "data": "echo PTY_ALIVE_TEST\n"
    });
    ws_stream
        .send(Message::Text(input_msg.to_string().into()))
        .await
        .expect("send input");

    // Read until output contains PTY_ALIVE_TEST
    let mut received_output = Vec::new();
    let timeout = Duration::from_secs(5);
    let start = std::time::Instant::now();

    while start.elapsed() < timeout {
        if let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(500), ws_stream.next()).await {
            match msg {
                Message::Binary(bin) => {
                    received_output.extend_from_slice(&bin);
                    let s = String::from_utf8_lossy(&received_output);
                    if s.contains("PTY_ALIVE_TEST") {
                        break;
                    }
                }
                Message::Text(txt) => {
                    received_output.extend_from_slice(txt.as_bytes());
                    let s = String::from_utf8_lossy(&received_output);
                    if s.contains("PTY_ALIVE_TEST") {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    let output_str = String::from_utf8_lossy(&received_output);
    assert!(
        output_str.contains("PTY_ALIVE_TEST"),
        "expected output to contain PTY_ALIVE_TEST, got: {output_str}"
    );

    // Send resize
    let resize_msg = serde_json::json!({
        "type": "resize",
        "cols": 120,
        "rows": 40
    });
    ws_stream
        .send(Message::Text(resize_msg.to_string().into()))
        .await
        .expect("send resize");

    // Disconnect client 1
    drop(ws_stream);
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Check sessions list includes test-sess-1
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{addr}/sessions?token={token}"))
        .send()
        .await
        .expect("list sessions");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json");
    let sessions = body["sessions"].as_array().expect("sessions array");
    assert!(sessions.iter().any(|s| s["id"] == "test-sess-1"));

    // Connect client 2 to same session -> scrollback replay must include PTY_ALIVE_TEST
    let mut req2 = ws_url.into_client_request().expect("request 2");
    req2.headers_mut().insert(
        "Origin",
        "http://localhost:5758".parse().expect("valid header"),
    );

    let (mut ws_stream2, _) = connect_async(req2).await.expect("ws reconnect");
    let mut replay_output = Vec::new();
    let start2 = std::time::Instant::now();
    while start2.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(Ok(Message::Binary(bin)))) =
            tokio::time::timeout(Duration::from_millis(500), ws_stream2.next()).await
        {
            replay_output.extend_from_slice(&bin);
            let s = String::from_utf8_lossy(&replay_output);
            if s.contains("PTY_ALIVE_TEST") {
                break;
            }
        }
    }

    let replay_str = String::from_utf8_lossy(&replay_output);
    assert!(
        replay_str.contains("PTY_ALIVE_TEST"),
        "reconnected client should receive scrollback replay"
    );
    drop(ws_stream2);

    // Close session explicitly via POST /sessions/{id}/close
    let close_resp = client
        .post(format!("http://{addr}/sessions/test-sess-1/close?token={token}"))
        .send()
        .await
        .expect("close session");
    assert_eq!(close_resp.status(), 204);

    handle.shutdown().await;
}

#[tokio::test]
async fn test_lru_session_eviction() {
    let (addr, token, handle) = spawn_test_server(2).await;

    // Create session 1
    let ws_url1 = format!("ws://{addr}/ws?session=sess-1&token={token}");
    let (ws1, _) = connect_async(ws_url1.into_client_request().unwrap()).await.unwrap();
    drop(ws1); // now sess-1 has 0 subscribers

    tokio::time::sleep(Duration::from_millis(100)).await;

    // Create session 2
    let ws_url2 = format!("ws://{addr}/ws?session=sess-2&token={token}");
    let (ws2, _) = connect_async(ws_url2.into_client_request().unwrap()).await.unwrap();
    drop(ws2); // now sess-2 has 0 subscribers

    tokio::time::sleep(Duration::from_millis(100)).await;

    // Create session 3 -> capacity is 2 -> sess-1 (least recently active) evicted!
    let ws_url3 = format!("ws://{addr}/ws?session=sess-3&token={token}");
    let (ws3, _) = connect_async(ws_url3.into_client_request().unwrap()).await.unwrap();
    drop(ws3);

    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{addr}/sessions?token={token}"))
        .send()
        .await
        .expect("list sessions");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json");
    let sessions = body["sessions"].as_array().expect("sessions array");

    let ids: Vec<&str> = sessions.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert!(!ids.contains(&"sess-1"), "sess-1 should have been evicted");
    assert!(ids.contains(&"sess-2"));
    assert!(ids.contains(&"sess-3"));

    handle.shutdown().await;
}
