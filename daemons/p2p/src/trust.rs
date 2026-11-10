//! Kepercayaan kontak ("trusted") — bukti fisik pertemuan (mDNS-neighbor sekarang,
//! QR nanti), preferensi LOKAL node ini saja, TIDAK di-CRDT-sync ke peer manapun.
//! Kalau field ini hidup di ContactStore (Automerge, ikut full-merge via
//! CONTACT_SYNC_ALPN), itu membuka celah: peer mana pun bisa broadcast trusted="1" utk
//! endpoint_id siapa pun lewat gossip sync biasa, menimpa nilai lokal begitu di-merge. Dipisah
//! persis pola pins.rs (§2b) + divalidasi di boundary HTTP (contacts.rs::upsert_contact)
//! thd node.lan_neighbors sebelum ditulis di sini. Lihat
//! docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §3.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use axum::{extract::State, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::state::Node;
use crate::util::{atomic_write, now_ms};

#[derive(Serialize, Deserialize, Default)]
struct TrustFile {
    #[serde(default)]
    trusted: BTreeSet<String>,
}

pub(crate) struct TrustStore {
    path: PathBuf,
    data: TrustFile,
}

impl TrustStore {
    pub(crate) fn load_or_create(path: &Path) -> Self {
        let data = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { path: path.to_path_buf(), data }
    }

    pub(crate) fn is_trusted(&self, id: &str) -> bool {
        self.data.trusted.contains(id)
    }

    pub(crate) fn set(&mut self, id: &str, trusted: bool) -> Result<()> {
        if trusted {
            self.data.trusted.insert(id.to_string());
        } else {
            self.data.trusted.remove(id);
        }
        atomic_write(&self.path, &serde_json::to_vec_pretty(&self.data)?)
            .context("tulis trusted_contacts.json")
    }
}

// --- QR trust-binding: nonce challenge-response ------------------------------
// QR yang lama (endpoint_id polos) sama lemahnya dgn ketik ID manual — screenshot
// bisa disebar/dipakai ulang kapan saja. Nonce singkat-umur + verifikasi P2P
// real-time bikin QR benar-benar bukti "baru saja lihat layar orang ini".

pub(crate) const TRUST_QR_ALPN: &[u8] = b"dlabsos/p2p/trust-qr/0";
const QR_NONCE_TTL_MS: i64 = 120_000; // 2 menit — cukup lama utk screenshot+paste,
                                       // cukup pendek supaya bukti "baru saja" berarti.
const QR_VERIFY_TIMEOUT: Duration = Duration::from_secs(10); // pola sama ConnectReq (diagnostics.rs)
const QR_NONCE_BYTES: usize = 16;

fn gen_nonce() -> String {
    use rand_core::{OsRng, RngCore};
    let mut buf = [0u8; QR_NONCE_BYTES];
    OsRng.fill_bytes(&mut buf);
    crate::util::to_hex(&buf)
}

/// Sisi A (nampilin QR) — dipanggil `SettingsDialog` tiap buka/refresh QR.
pub(crate) async fn issue_qr_nonce(State(node): State<Node>) -> impl IntoResponse {
    let now = now_ms();
    let nonce = {
        let mut nonces = node.qr_nonces.lock().await;
        nonces.retain(|_, exp| *exp > now); // sweep lazy, tak perlu tick terpisah
        let nonce = gen_nonce();
        nonces.insert(nonce.clone(), now + QR_NONCE_TTL_MS);
        nonce
    };
    Json(json!({ "nonce": nonce, "expires_at": now + QR_NONCE_TTL_MS }))
}

/// Sisi B (scan) — dipanggil `contacts.rs::upsert_contact`. Dial A, kirim nonce,
/// tunggu "ok" dlm timeout. Sinkron di dalam HTTP handler — presedan sama
/// `diagnostics.rs::connect` (POST /connect sudah dial live synchronous).
pub(crate) async fn verify_qr_nonce(node: &Node, peer: iroh::EndpointId, nonce: &str) -> bool {
    let conn = match tokio::time::timeout(QR_VERIFY_TIMEOUT, node.endpoint.connect(peer, TRUST_QR_ALPN))
        .await
    {
        Ok(Ok(c)) => c,
        _ => return false,
    };
    let Ok((mut send, mut recv)) = conn.open_bi().await else {
        return false;
    };
    if send.write_all(nonce.as_bytes()).await.is_err() {
        return false;
    }
    let _ = send.finish();
    matches!(recv.read_to_end(16).await, Ok(reply) if reply == b"ok")
}

#[derive(Clone)]
pub(crate) struct TrustQrProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for TrustQrProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrustQrProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for TrustQrProto {
    /// Sisi A menerima: baca nonce, cek+consume (one-time-use, cegah replay),
    /// balas "ok"/"no". Satu request-reply per koneksi, bukan loop.
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        let Ok((mut send, mut recv)) = conn.accept_bi().await else {
            return Ok(());
        };
        let Ok(raw) = recv.read_to_end(128).await else {
            return Ok(());
        };
        let nonce = String::from_utf8_lossy(&raw).to_string();
        let now = now_ms();
        let ok = matches!(self.node.qr_nonces.lock().await.remove(&nonce), Some(exp) if exp > now);
        let _ = send.write_all(if ok { b"ok" } else { b"no" }).await;
        let _ = send.finish();
        Ok(())
    }
}
