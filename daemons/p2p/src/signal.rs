//! Signaling WebRTC opaque — relay SDP/ICE mentah antar-peer lewat `SIGNAL_ALPN`.
//! Payload `data` tidak ditafsir kernel (byte media call/screen-share tetap
//! browser↔browser, daemon cuma tukar sinyal setup).

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use iroh::EndpointId;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

use crate::state::Node;
use crate::util::{bad_request, emit};

pub(crate) const SIGNAL_ALPN: &[u8] = b"dlabsos/p2p/signal/0";
const SIGNAL_ACK_TIMEOUT: Duration = Duration::from_secs(5);

/// Terima sinyal WebRTC dari peer → emit {type:'signal', from, data} ke SSE.
#[derive(Clone)]
pub(crate) struct SignalProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for SignalProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignalProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for SignalProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        // Bukti hidup inbound (kanal QUIC terautentikasi) — lihat liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate anti call-injection (WS-E-P2): cuma terima signaling dari KONTAK dikenal —
        // orang asing tak boleh inject SDP/ICE (spam call / manipulasi ICE). Pola sama blob.rs.
        if !self.node.contacts.lock().await.is_known(&from) {
            return Ok(());
        }
        while let Ok((_send, mut recv)) = conn.accept_bi().await {
            let raw = match recv.read_to_end(256 * 1024).await {
                Ok(d) => d,
                Err(_) => break,
            };
            if let Ok(data) = serde_json::from_slice::<Value>(&raw) {
                emit(
                    &self.node.events,
                    json!({ "type": "signal", "from": from, "data": data }),
                );
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(crate) struct SignalReq {
    peer: String,
    data: Value,
}

/// Relay satu sinyal WebRTC (offer/answer/ICE) ke peer. Best-effort (WebRTC toleran ulang).
pub(crate) async fn send_signal(
    State(node): State<Node>,
    Json(req): Json<SignalReq>,
) -> impl IntoResponse {
    let peer: EndpointId = match req.peer.parse() {
        Ok(p) => p,
        Err(_) => return bad_request("peer invalid"),
    };
    let conn = match node.endpoint.connect(peer, SIGNAL_ALPN).await {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("connect: {e}") })),
            )
                .into_response()
        }
    };
    let mut acked = false;
    if let Ok((mut send, _recv)) = conn.open_bi().await {
        let payload = serde_json::to_vec(&req.data).unwrap_or_default();
        let _ = send.write_all(&payload).await;
        let _ = send.finish();
        // Jeda tetap kalah dari latensi jalur relay; tunggu penerima mengakui byte-nya sebelum koneksi drop.
        acked = matches!(
            tokio::time::timeout(SIGNAL_ACK_TIMEOUT, send.stopped()).await,
            Ok(Ok(None))
        );
    }
    Json(json!({ "ok": true, "acked": acked })).into_response()
}
