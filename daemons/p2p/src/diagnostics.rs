//! Diagnostik & identitas: `/identity`, `/config`, `/connect`, `/lan/neighbors`,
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

/// ALPN diagnostik ping/pong (dipakai `/connect` mengukur path direct/relay).
pub(crate) const PING_ALPN: &[u8] = b"dlabsos/p2p/0";

pub(crate) async fn identity(State(node): State<Node>) -> impl IntoResponse {
    // `nickname` = handle-diri yang dilahirkan daemon (`prepare_local`). Dipakai Laravel
    // sbg jaring cold-start: kalau mirror SSE belum sempat sinkron (proses baru banget),
    // baca sekali dari sini (on-demand, bukan poll).
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    Json(json!({
        "endpoint_id": node.self_id,
        "nickname": nickname,
        "alpn": String::from_utf8_lossy(PING_ALPN),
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

/// `POST /config/nickname/refresh` — nudge (BUKAN sumber nickname baru): daemon re-baca
/// nickname dari config.json (sumber kebenaran tetap Settings/config), tulis ke ContactStore
/// SEKARANG, lalu push segera ke peer terhubung. Dipakai Laravel sesudah `writeDaemonConfig()`
/// supaya ganti nickname nyebar dalam hitungan detik, tak nunggu heartbeat 1 jam (WS-D).
pub(crate) async fn refresh_nickname(State(node): State<Node>) -> impl IntoResponse {
    // Nudge ini dipanggil Laravel PERSIS setelah `writeDaemonConfig()` — jadi ini sinyal
    // andal "config.json baru ditulis (presence_url tersedia)". Bangunkan `spawn_directory_bootstrap`
    // yang mungkin sedang menunggu config di fresh boot, SEBELUM early-return nickname-kosong:
    // event yang dimau = "config berubah", lebih luas dari "nickname ada".
    node.config_ready.notify_waiters();
    let cfg = Settings::load(&node.config_path);
    let Some(name) = cfg.presence_name.filter(|s| !s.is_empty()) else {
        return Json(json!({ "ok": true, "skipped": "nickname kosong" })).into_response();
    };
    {
        let mut store = node.contacts.lock().await;
        if let Err(e) = store
            .upsert_nickname(&node.self_id, &name, crate::util::now_ms())
            .and_then(|_| store.save())
        {
            return bad_request(&e.to_string());
        }
    }
    crate::tasks::push_self_nickname(&node).await;
    // Sinkronkan cermin Laravel (via `p2p:listen` yang subscribe SSE) saat nickname berubah
    // dari jalur override — supaya `p2p_effective_nickname` ikut ter-update seketika.
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    crate::util::emit(
        &node.events,
        json!({ "type": "identity", "endpoint_id": node.self_id, "nickname": nickname }),
    );
    Json(json!({ "ok": true })).into_response()
}

pub(crate) async fn lan_list_neighbors(State(node): State<Node>) -> impl IntoResponse {
    let list: Vec<NeighborInfo> = node.lan_neighbors.lock().await.values().cloned().collect();
    Json(json!({ "neighbors": list }))
}

pub(crate) async fn presence_online(State(node): State<Node>) -> impl IntoResponse {
    let peers: Vec<String> = node.online_peer_ids().await;
    Json(json!({ "peers": peers }))
}

/// `GET /gossip/stats` — pembacaan mentah metrik iroh-gossip, dari sisi ACTOR-nya.
///
/// Ini sumber yang independen dari pembukuan kita sendiri. `GET /topics` dan
/// `/presence/online` sama-sama turunan event `NeighborUp`/`NeighborDown` yang sampai ke
/// `topic_reader`; kalau satu event hilang, keduanya berbohong dengan cara yang sama dan
/// diagnosis apa pun di atasnya ikut salah (persis peringatan "angka neighbors bisa BASI" di
/// `plugins/DChat/docs/20260809-02`). Counter di sini dihitung di dalam iroh-gossip, jadi ia
/// memisahkan tiga dunia yang dari luar kelihatan identik:
///   - `neighbor_up` tetap 0 + `actor_tick_dialer_failure` naik → koneksi swarm tak pernah jadi;
///   - `neighbor_up` > 0 tapi `msgs_data_recv` 0 → keanggotaan ada, data broadcast tak mengalir;
///   - `msgs_data_recv` > 0 tapi reader kita diam → cacatnya di kode kita, bukan di gossip.
///
/// Global untuk seluruh proses (iroh-gossip tak memecah metrik per-topic), jadi bacalah
/// sebagai DELTA antara dua pembacaan, bukan angka mutlak.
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
        // Satu-satunya angka di sini yang BUKAN milik iroh-gossip — sengaja ditempelkan,
        // karena ia memisahkan dunia keempat yang dari luar identik dengan ketiganya:
        // `msgs_data_recv` naik + reader kita jalan, tapi pelanggan `/events` yang tertinggal
        // membuat event tak pernah sampai ke aplikasi. Sebelum ada angka ini, kasus itu tak
        // meninggalkan jejak apa pun. Seumur proses, baca sebagai delta seperti yang lain.
        "events_dropped": node.events_dropped.load(std::sync::atomic::Ordering::Relaxed),
    }))
}

#[derive(Deserialize)]
pub(crate) struct PresenceSearchQuery {
    handle: String,
}

/// Proxy `GET {presence_url}/presence?handle=` ke Cloudflare Worker presence cache.
pub(crate) async fn presence_search(
    State(node): State<Node>,
    Query(q): Query<PresenceSearchQuery>,
) -> impl IntoResponse {
    let cfg = Settings::load(&node.config_path);
    let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) else {
        return bad_request("presence tak dikonfigurasi (presence_url kosong)");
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
            warn!(error = %e, "presence search gagal menghubungi worker");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "presence worker tak terjangkau" })),
            )
                .into_response()
        }
    }
}

/// Ping/pong ALPN diagnostik.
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
        Err(_) => return bad_request("peer bukan endpoint_id hex valid"),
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
