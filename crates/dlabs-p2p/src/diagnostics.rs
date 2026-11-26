//! Diagnostics and identity: `/identity`, `/config`, `/connect`, `/lan/neighbors`,
//! `/presence/*`, ping/pong ALPN.

use std::time::{Duration, Instant};

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use iroh::EndpointId;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::warn;

use crate::settings::Settings;
use crate::state::{NeighborInfo, Node};
use crate::util::bad_request;

/// Diagnostic ping/pong ALPN used by `/connect` to measure the direct/relay path.
pub(crate) const PING_ALPN: &[u8] = b"dlabsos/p2p/0";

pub(crate) async fn identity(State(node): State<Node>) -> impl IntoResponse {
    // Cold-start safety net for Laravel when its SSE mirror has not synced yet.
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    Json(json!({
        "endpoint_id": node.self_id,
        "nickname": nickname,
        "alpn": String::from_utf8_lossy(PING_ALPN),
    }))
}

/// `/relay`: home relay connectivity, so "relay down" can be told apart from "peer down" without reading logs.
pub(crate) async fn relay_status(State(node): State<Node>) -> impl IntoResponse {
    use iroh::Watcher;
    let relays: Vec<Value> = node
        .endpoint
        .home_relay_status()
        .get()
        .iter()
        .map(|s| {
            json!({
                "url": s.url().to_string(),
                "connected": s.is_connected(),
                "last_error": s.last_error().map(|e| e.to_string()),
            })
        })
        .collect();
    Json(json!({
        "disabled": Settings::load(&node.config_path).relay_disabled(),
        "connected": relays.iter().any(|r| r["connected"] == true),
        "relays": relays,
    }))
}

pub(crate) async fn get_config(State(node): State<Node>) -> impl IntoResponse {
    Json(Settings::load(&node.config_path))
}

pub(crate) async fn set_config(
    State(node): State<Node>,
    Json(cfg): Json<Settings>,
) -> impl IntoResponse {
    match cfg.save(&node.config_path) {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "restart_required": true })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/// Re-reads the nickname from config.json, stores it and pushes it to peers now; `false` = no nickname configured.
pub(crate) async fn refresh_nickname_internal(node: &Node) -> anyhow::Result<bool> {
    // Must fire before the empty-nickname early return: the signal means "config changed", not "nickname set".
    node.config_ready.notify_waiters();
    let cfg = Settings::load(&node.config_path);
    let Some(name) = cfg.presence_name.filter(|s| !s.is_empty()) else {
        return Ok(false);
    };
    {
        let mut store = node.contacts.lock().await;
        store.upsert_nickname(&node.self_id, &name, crate::util::now_ms())?;
        store.save()?;
    }
    crate::tasks::push_self_nickname(node).await;
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    crate::util::emit(
        &node.events,
        json!({ "type": "identity", "endpoint_id": node.self_id, "nickname": nickname }),
    );
    Ok(true)
}

/// `POST /config/nickname/refresh`.
pub(crate) async fn refresh_nickname(State(node): State<Node>) -> impl IntoResponse {
    match refresh_nickname_internal(&node).await {
        Ok(true) => Json(json!({ "ok": true })).into_response(),
        Ok(false) => Json(json!({ "ok": true, "skipped": "empty nickname" })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

pub(crate) async fn lan_neighbors_internal(node: &Node) -> Vec<NeighborInfo> {
    node.lan_neighbors.lock().await.values().cloned().collect()
}

pub(crate) async fn lan_list_neighbors(State(node): State<Node>) -> impl IntoResponse {
    Json(json!({ "neighbors": lan_neighbors_internal(&node).await }))
}

pub(crate) async fn presence_online(State(node): State<Node>) -> impl IntoResponse {
    let peers: Vec<String> = node.online_peer_ids().await;
    Json(json!({ "peers": peers }))
}

/// `GET /gossip/stats` — raw iroh-gossip actor metrics, independent of our own bookkeeping; process-global, read as deltas.
pub(crate) async fn gossip_stats(State(node): State<Node>) -> impl IntoResponse {
    let m = node.gossip.metrics();
    Json(json!({
        "neighbor_up": m.neighbor_up.get(),
        "neighbor_down": m.neighbor_down.get(),
        "msgs_data_sent": m.msgs_data_sent.get(),
        "msgs_data_recv": m.msgs_data_recv.get(),
        "msgs_data_sent_size": m.msgs_data_sent_size.get(),
        "msgs_data_recv_size": m.msgs_data_recv_size.get(),
        "msgs_ctrl_sent": m.msgs_ctrl_sent.get(),
        "msgs_ctrl_recv": m.msgs_ctrl_recv.get(),
        "actor_tick_dialer": m.actor_tick_dialer.get(),
        "actor_tick_dialer_success": m.actor_tick_dialer_success.get(),
        "actor_tick_dialer_failure": m.actor_tick_dialer_failure.get(),
        "actor_tick_main": m.actor_tick_main.get(),
        // Not an iroh-gossip metric: counts events lost to lagging `/events` subscribers.
        "events_dropped": node.events_dropped.load(std::sync::atomic::Ordering::Relaxed),
    }))
}

#[derive(Deserialize)]
pub(crate) struct PresenceSearchQuery {
    handle: String,
}

/// Proxies `GET {presence_url}/presence?handle=` to the Cloudflare Worker presence cache.
pub(crate) async fn presence_search(
    State(node): State<Node>,
    Query(q): Query<PresenceSearchQuery>,
) -> impl IntoResponse {
    let cfg = Settings::load(&node.config_path);
    let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) else {
        return bad_request("presence not configured (presence_url is empty)");
    };
    let client = reqwest::Client::new();
    match client
        .get(format!("{url}/presence"))
        .query(&[("handle", &q.handle)])
        .send()
        .await
    {
        Ok(resp) => {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            match resp.json::<Value>().await {
                Ok(body) => (status, Json(body)).into_response(),
                Err(e) => (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response(),
            }
        }
        Err(e) => {
            warn!(error = %e, "presence search failed to reach the worker");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "presence worker unreachable" })),
            )
                .into_response()
        }
    }
}

/// Diagnostic ping/pong ALPN handler.
#[derive(Debug, Clone)]
pub(crate) struct PingPong;

impl iroh::protocol::ProtocolHandler for PingPong {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let _ = recv.read_to_end(4096).await;
            let _ = send.write_all(b"pong").await;
            let _ = send.finish();
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(crate) struct ConnectReq {
    peer: String,
    timeout_secs: Option<u64>,
}

pub(crate) async fn connect(
    State(node): State<Node>,
    Json(req): Json<ConnectReq>,
) -> impl IntoResponse {
    let peer: EndpointId = match req.peer.parse() {
        Ok(id) => id,
        Err(_) => return bad_request("peer is not a valid hex endpoint_id"),
    };
    let budget = Duration::from_secs(req.timeout_secs.unwrap_or(10).clamp(2, 30));
    let started = Instant::now();

    let conn = match tokio::time::timeout(budget, node.endpoint.connect(peer, PING_ALPN)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "connected": false, "error": format!("connect: {e}") })),
            )
                .into_response()
        }
        Err(_) => {
            return (
                StatusCode::GATEWAY_TIMEOUT,
                Json(json!({ "connected": false, "error": "timeout" })),
            )
                .into_response()
        }
    };

    let mut ponged = false;
    if let Ok((mut send, mut recv)) = conn.open_bi().await {
        if send.write_all(b"ping").await.is_ok() && send.finish().is_ok() {
            if let Ok(buf) = recv.read_to_end(64).await {
                ponged = buf == b"pong";
            }
        }
    }

    let mut path = "unknown";
    let mut relay_urls = std::collections::BTreeSet::new();
    let mut direct_addrs = std::collections::BTreeSet::new();
    while started.elapsed() < budget {
        if let Some(info) = node.endpoint.remote_info(peer).await {
            let (mut d, mut r) = (false, false);
            for a in info.addrs() {
                let active = matches!(a.usage(), iroh::endpoint::TransportAddrUsage::Active);
                match a.addr() {
                    iroh::TransportAddr::Ip(sa) if active => {
                        d = true;
                        direct_addrs.insert(sa.to_string());
                    }
                    iroh::TransportAddr::Relay(u) if active => {
                        r = true;
                        relay_urls.insert(u.to_string());
                    }
                    _ => {}
                }
            }
            path = match (d, r) {
                (true, true) => "mixed",
                (true, false) => "direct",
                (false, true) => "relay",
                _ => "unknown",
            };
            if d {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    Json(json!({
        "connected": true, "ponged": ponged, "peer": peer.to_string(), "path": path,
        "relay_urls": relay_urls.into_iter().collect::<Vec<_>>(),
        "direct_addrs": direct_addrs.into_iter().collect::<Vec<_>>(),
        "elapsed_ms": started.elapsed().as_millis() as u64,
    }))
    .into_response()
}
