//! Sambungan `p2pd` ke crate [`terowongan`] — pipa stream tinggal di sana, dipakai
//! bersama biner `terowongand` yang dipasang di mesin jauh.
//!
//! Yang tersisa di berkas ini cuma yang memang milik kernel: direktori kontak sebagai
//! gerbang, pembukuan liveness, dan pembungkus axum-nya.

use axum::{extract::State, response::IntoResponse, Json};

use crate::state::Node;

pub(crate) use terowongan::{spawn_forwarders, StreamState, STREAM_ALPN};

pub(crate) type StreamProto = terowongan::StreamProto<Node>;

impl terowongan::Inang for Node {
    fn endpoint(&self) -> &iroh::Endpoint {
        &self.endpoint
    }

    fn streams(&self) -> &std::sync::Arc<StreamState> {
        &self.streams
    }

    async fn gerbang_kontak(&self, from: &str) -> Result<(), String> {
        if self.contacts.lock().await.is_known(from) {
            Ok(())
        } else {
            Err("peer bukan kontak dikenal".into())
        }
    }

    async fn tandai_hidup(&self, from: &str) {
        crate::liveness::mark_alive(self, from).await;
    }

    fn lapisan(&self) -> &'static [&'static str] {
        &["peers", "kontak"]
    }
}

pub(crate) async fn streams_status(State(node): State<Node>) -> impl IntoResponse {
    Json(terowongan::status(&node).await)
}
