//! WebSocket handler implementing Pusher Channels protocol 7.

use crate::auth::verify_channel_auth;
use crate::state::{RealtimeState, SocketSession};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tracing::{debug, warn};

static SOCKET_COUNTER: AtomicU64 = AtomicU64::new(100_000);

fn generate_socket_id() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let counter = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{secs}.{counter}")
}

fn parse_channel_payload(data: Option<&Value>) -> (String, Option<String>, Option<String>) {
    let obj: Option<Value> = match data {
        Some(Value::Object(_)) => data.cloned(),
        Some(Value::String(s)) => serde_json::from_str(s).ok(),
        _ => None,
    };

    let channel = obj
        .as_ref()
        .and_then(|o| o.get("channel"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let auth = obj
        .as_ref()
        .and_then(|o| o.get("auth"))
        .and_then(Value::as_str)
        .map(|s| s.to_string());

    let channel_data = obj
        .as_ref()
        .and_then(|o| o.get("channel_data"))
        .and_then(Value::as_str)
        .map(|s| s.to_string());

    (channel, auth, channel_data)
}

pub async fn ws_upgrade_handler(
    State(state): State<RealtimeState>,
    AxumPath(app_key): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    if app_key != state.config.app_key {
        return (
            StatusCode::NOT_FOUND,
            "Invalid or unknown Pusher application key",
        )
            .into_response();
    }

    let protocol = params.get("protocol").and_then(|p| p.parse::<u32>().ok()).unwrap_or(7);
    if protocol < 7 {
        debug!(protocol = protocol, "Unsupported client Pusher protocol");
    }

    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: RealtimeState) {
    let socket_id = generate_socket_id();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    {
        let mut sess = state.sessions.write().await;
        sess.insert(
            socket_id.clone(),
            SocketSession {
                socket_id: socket_id.clone(),
                sender: tx.clone(),
                channels: HashSet::new(),
            },
        );
    }

    // Send pusher:connection_established
    let established_payload = json!({
        "event": "pusher:connection_established",
        "data": json!({
            "socket_id": socket_id,
            "activity_timeout": state.config.activity_timeout_secs,
        }).to_string(),
    });

    let _ = tx.send(Message::Text(established_payload.to_string().into()));

    let (mut ws_sender, mut ws_receiver) = socket.split();

    // Spawn writer task
    let writer_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_sender.send(msg).await.is_err() {
                break;
            }
        }
    });

    // Reader loop
    while let Some(Ok(msg)) = ws_receiver.next().await {
        match msg {
            Message::Text(text) => {
                let parsed: Value = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(e) => {
                        debug!("Invalid JSON from socket {}: {}", socket_id, e);
                        continue;
                    }
                };

                let Some(event) = parsed.get("event").and_then(Value::as_str) else {
                    continue;
                };

                match event {
                    "pusher:ping" => {
                        let pong = json!({
                            "event": "pusher:pong",
                            "data": "{}",
                        });
                        let _ = tx.send(Message::Text(pong.to_string().into()));
                    }
                    "pusher:subscribe" => {
                        let (channel, auth, channel_data) = parse_channel_payload(parsed.get("data"));
                        if channel.is_empty() {
                            continue;
                        }

                        // Verify private or presence channels
                        let is_private = channel.starts_with("private-");
                        let is_presence = channel.starts_with("presence-");

                        if is_private || is_presence {
                            let authorized = auth.as_ref().is_some_and(|a| {
                                verify_channel_auth(
                                    &socket_id,
                                    &channel,
                                    channel_data.as_deref(),
                                    a,
                                    &state.config.app_secret,
                                    &state.config.app_key,
                                )
                            });

                            if !authorized {
                                warn!(socket_id = %socket_id, channel = %channel, "Unauthorized private channel subscription rejected");
                                let error = json!({
                                    "event": "pusher:error",
                                    "data": {
                                        "code": 4009,
                                        "message": "Connection is unauthorized"
                                    }
                                });
                                let _ = tx.send(Message::Text(error.to_string().into()));
                                continue;
                            }
                        }

                        state.subscribe_channel(&socket_id, &channel).await;

                        let success_frame = json!({
                            "event": "pusher_internal:subscription_succeeded",
                            "channel": channel,
                            "data": "{}",
                        });
                        let _ = tx.send(Message::Text(success_frame.to_string().into()));
                    }
                    "pusher:unsubscribe" => {
                        let (channel, _, _) = parse_channel_payload(parsed.get("data"));
                        if !channel.is_empty() {
                            state.unsubscribe_channel(&socket_id, &channel).await;
                        }
                    }
                    _ if event.starts_with("client-") => {
                        // Client-to-client event forwarding on private/presence channels
                        let channel = parsed.get("channel").and_then(Value::as_str).unwrap_or_default();
                        if (channel.starts_with("private-") || channel.starts_with("presence-"))
                            && !channel.is_empty()
                        {
                            let broadcaster = crate::broadcaster::Broadcaster::new(state.clone());
                            let data_val = parsed.get("data").cloned().unwrap_or(Value::Null);
                            broadcaster
                                .broadcast(channel, event, &data_val, Some(&socket_id))
                                .await;
                        }
                    }
                    _ => {}
                }
            }
            Message::Close(_) => break,
            Message::Ping(p) => {
                let _ = tx.send(Message::Pong(p));
            }
            _ => {}
        }
    }

    writer_task.abort();
    state.remove_connection(&socket_id).await;
    debug!(socket_id = %socket_id, "WebSocket session disconnected and cleaned up");
}
