//! Opaque WebRTC signaling: relays raw SDP/ICE between peers over `SIGNAL_ALPN`.
//! The kernel never interprets `data`; media stays browser-to-browser.

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use iroh::EndpointId;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

use crate::state::Node;
use crate::util::{bad_request, emit};

pub(crate) const SIGNAL_ALPN: &[u8] = b"dlabsos/p2p/signal/0";
const SIGNAL_ACK_TIMEOUT: Duration = Duration::from_secs(5);

/// Receives WebRTC signals from peers and emits {type:'signal', from, data} to SSE.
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
        crate::liveness::mark_alive(&self.node, &from).await;
        // Strangers must not inject SDP/ICE; accept signaling from known contacts only.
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

/// Relays one WebRTC signal (offer/answer/ICE) to a peer, best-effort.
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
        // A fixed delay loses to relay latency; wait for the receiver to ack the bytes before the connection drops.
        acked = matches!(
            tokio::time::timeout(SIGNAL_ACK_TIMEOUT, send.stopped()).await,
            Ok(Ok(None))
        );
    }
    Json(json!({ "ok": true, "acked": acked })).into_response()
}

pub(crate) async fn signal_send_internal(node: &Node, peer_str: &str, data: Value) -> anyhow::Result<()> {
    use anyhow::Context;
    let peer: EndpointId = peer_str.parse().context("invalid peer endpoint_id")?;
    let conn = node.endpoint.connect(peer, SIGNAL_ALPN).await.context("connect signal")?;
    if let Ok((mut send, _recv)) = conn.open_bi().await {
        let payload = serde_json::to_vec(&data)?;
        send.write_all(&payload).await?;
        let _ = send.finish();
        let _ = tokio::time::timeout(SIGNAL_ACK_TIMEOUT, send.stopped()).await;
    }
    Ok(())
}
