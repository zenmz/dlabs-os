//! Glue between `p2pd` and the [`terowongan`] crate, which owns the stream pipes.
//! Only kernel-owned parts remain: contact gate, liveness bookkeeping, axum wrapper.

use axum::{extract::State, response::IntoResponse, Json};

use crate::state::Node;

pub(crate) use terowongan::{spawn_forwarders, StreamState, STREAM_ALPN};

pub(crate) type StreamProto = terowongan::StreamProto<Node>;

impl terowongan::Host for Node {
    fn endpoint(&self) -> &iroh::Endpoint {
        &self.endpoint
    }

    fn streams(&self) -> &std::sync::Arc<StreamState> {
        &self.streams
    }

    async fn contact_gate(&self, from: &str) -> Result<(), String> {
        if self.contacts.lock().await.is_known(from) {
            Ok(())
        } else {
            Err("peer is not a known contact".into())
        }
    }

    async fn note_alive(&self, from: &str) {
        crate::liveness::mark_alive(self, from).await;
    }

    fn layers(&self) -> &'static [&'static str] {
        &["peers", "kontak"]
    }
}

pub(crate) async fn streams_status(State(node): State<Node>) -> impl IntoResponse {
    Json(terowongan::status(&node).await)
}
