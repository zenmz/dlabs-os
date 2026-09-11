//! Transfer file opaque 1:1 di atas QUIC iroh — kanal terautentikasi (`remote_id()`),
//! gating "kontak dikenal" (`ContactStore::is_known`), simpan content-addressed sha256.

use axum::{
    extract::{Path as AxPath, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::warn;

use crate::state::Node;
use crate::blob_store::BlobOrigin;
use crate::util::{bad_request, emit, next_ts, now_ms, to_hex};

/// ALPN transfer file. Wire: `[u32 LE header_len][header JSON][body stream per-chunk]`.
pub(crate) const BLOB_ALPN: &[u8] = b"dlabsos/p2p/blob/1";
/// ALPN TARIK byte file (pull) — pelengkap store-and-forward "lite": pengirim SELALU simpan
/// salinan lokal (lihat `send_blob`), jadi penerima yg offline saat kirim bisa MENARIK byte
/// dari pengirim begitu pengirim online, tanpa relay. Wire (requester→owner): `[u32 LE
/// id_len][id ascii-hex]`; balasan (owner→requester): `[1 byte status: b'1' ada / b'0'
/// tak ada]`, lalu bila ada `[u32 LE mime_len][mime][body stream per-chunk]`.
pub(crate) const BLOB_PULL_ALPN: &[u8] = b"dlabsos/p2p/blob-pull/0";
/// Batas ukuran body (dipakai juga oleh `DefaultBodyLimit` di router).
pub(crate) const MAX_BLOB: usize = 64 * 1024 * 1024;
/// Chunk baca/tulis stream — cukup besar utk throughput, cukup kecil utk footprint memori.
const CHUNK: usize = 256 * 1024;
/// Interval emit progress (byte) — hindari flood SSE tiap chunk.
const PROGRESS_EVERY: u64 = 1024 * 1024;
/// Batas header JSON — sanity guard sebelum alokasi.
const MAX_HEADER: usize = 64 * 1024;
/// Batas waktu per-operasi baca saat MENARIK byte (pull) — cegah worker HTTP menggantung
/// selamanya bila peer (kontak dikenal) kirim status lalu diam tak menutup stream. Per-chunk
/// 256KB normal jauh di bawah ini; stall > timeout → abort transfer.
const PULL_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Batas waktu MEMBUKA koneksi (dial + open_bi) di jalur blob. Tanpa ini `connect` ke peer
/// yang benar-benar mati menunggu iroh menyerah sendiri — terukur menggantung > 4 menit,
/// selama itu worker HTTP tertahan dan UI penerima diam tanpa penanda. Lebih longgar dari
/// `DIRECT_DIAL_TIMEOUT` mailbox (4 detik) karena blob TAK punya fallback relay: hole-punch
/// yang lambat harus tetap kebagian kesempatan. Sekeluarga dgn PIN_DIAL_TIMEOUT (tasks.rs).
const BLOB_DIAL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize)]
struct BlobHeader {
    name: String,
    #[serde(default)]
    mime: String,
    #[serde(default)]
    size: u64,
}

fn hex_digest(bytes: &[u8]) -> String {
    to_hex(bytes)
}

/// `id` valid = sha256 hex, 64 karakter — sekaligus tolak path-traversal ('/', '..').
/// Satu-satunya definisi "id blob sah" di daemon; `blob_store` memakainya juga supaya penamaan
/// sidecar & gerbang pin tak pernah bisa menyimpang dari gerbang jalur kabel.
pub(crate) fn is_valid_blob_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Handler ALPN terima file. Gate `is_known(remote_id)` sebelum baca body apa pun.
#[derive(Clone)]
pub(crate) struct BlobProto {
    pub(crate) node: Node,
}

// ProtocolHandler mensyaratkan Debug; state daemon tak perlu ikut dicetak.
impl std::fmt::Debug for BlobProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for BlobProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        // Bukti hidup inbound (kanal QUIC terautentikasi) — lihat liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate SEBELUM baca body: terima file HANYA dari kontak dikenal (identitas
        // koneksi terverifikasi iroh, bukan klaim). Peer asing → drop diam-diam.
        if !self.node.contacts.lock().await.is_known(&from) {
            warn!(from = %from, "tolak file: pengirim bukan kontak dikenal");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = receive_one(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "transfer file gagal di tengah jalan");
                break;
            }
        }
        Ok(())
    }
}

async fn receive_one(
    node: &Node,
    from: &str,
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
) -> anyhow::Result<()> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf).await?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(
        header_len > 0 && header_len <= MAX_HEADER,
        "header_len tak wajar"
    );
    let mut header_buf = vec![0u8; header_len];
    recv.read_exact(&mut header_buf).await?;
    let meta: BlobHeader = serde_json::from_slice(&header_buf)?;

    let tmp_path = node.incoming_dir.join(format!("{}.tmp", next_ts()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut next_progress = PROGRESS_EVERY;
    let mut buf = vec![0u8; CHUNK];

    loop {
        let n = match recv.read(&mut buf).await {
            Ok(Some(n)) if n > 0 => n,
            Ok(_) => break, // None = FIN, stream selesai
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Err(e.into());
            }
        };
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).await?;
        received += n as u64;
        if received > MAX_BLOB as u64 {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            anyhow::bail!("file melebihi batas {MAX_BLOB} byte");
        }
        if received >= next_progress {
            emit(
                &node.events,
                json!({
                    "type": "file-progress", "direction": "receive", "from": from,
                    "received": received, "total": meta.size,
                }),
            );
            next_progress += PROGRESS_EVERY;
        }
    }
    drop(file);

    let id = hex_digest(hasher.finalize().as_slice());
    let final_path = node.incoming_dir.join(&id);
    if final_path.exists() {
        // Dedup — konten identik (hash sama) sudah tersimpan, buang duplikat.
        let _ = tokio::fs::remove_file(&tmp_path).await;
    } else {
        tokio::fs::rename(&tmp_path, &final_path).await?;
    }
    let mime_path = node.incoming_dir.join(format!("{id}.mime"));
    let _ = tokio::fs::write(&mime_path, meta.mime.as_bytes()).await;
    // Stempel SESUDAH byte ada di tempat final (pola `CustodyStore::commit`) — entri setengah
    // jadi tak boleh pernah terlihat pembukuan.
    node.blobs.stamp(&id, BlobOrigin::Remote, now_ms());

    let _ = send.write_all(b"ok").await;
    let _ = send.finish();
    emit(
        &node.events,
        json!({
            "type": "file", "from": from, "name": meta.name,
            "mime": meta.mime, "size": received, "id": id,
        }),
    );
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct SendBlobQuery {
    peer: String,
    name: String,
    #[serde(default)]
    mime: String,
}

/// `POST /blobs?peer=&name=&mime=` — browser upload byte ke daemon lokal (body), daemon
/// streaming per-chunk ke `peer` via BLOB_ALPN, tunggu ack sebelum balas.
///
/// Byte SELALU disimpan lokal lebih dulu, BARU dial. Peer tak terjangkau bukan kegagalan
/// fatal: balas `200 {ok:false, queued:true, id}` supaya pemanggil tetap punya id untuk
/// mencatat metadata, dan penerima menarik byte-nya belakangan lewat `/blobs/pull` (pengirim
/// jadi sumbernya). Kalau urutannya dibalik — dial dulu, simpan belakangan — kirim ke
/// peer offline balas 502 tanpa id sama sekali dan pesannya hilang tanpa jejak di pemanggil.
pub(crate) async fn send_blob(
    State(node): State<Node>,
    Query(q): Query<SendBlobQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let peer: EndpointId = match q.peer.parse() {
        Ok(p) => p,
        Err(_) => return bad_request("peer bukan endpoint_id valid"),
    };

    let mime = if q.mime.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        q.mime.clone()
    };

    // Salinan lokal + blob id (sha256 content-addressed, sama dgn yang dihitung penerima):
    // (a) pengirim bisa serve fileUrl(id) sendiri setelah reload, (b) pemanggil bisa merekam
    // metadata file pakai id ini → pesan file persisten lintas-sesi (WS-G), dan (c) jadi
    // sumber byte saat penerima menarik lewat BLOB_PULL_ALPN.
    let id = hex_digest(Sha256::digest(&body).as_slice());
    let final_path = node.incoming_dir.join(&id);
    if !final_path.exists() {
        let _ = std::fs::write(&final_path, &body);
    }
    let _ = std::fs::write(node.incoming_dir.join(format!("{id}.mime")), mime.as_bytes());
    // `Local` — kita yang mengunggahnya, jadi kita SUMBER pull bagi penerima yang belum
    // menarik. Itu yang membuatnya kebal LRU/TTL (dan kenapa ia punya plafonnya sendiri).
    node.blobs.stamp(&id, BlobOrigin::Local, now_ms());

    // Byte sudah aman di disk → setiap kegagalan transport di bawah ini "queued", bukan gagal.
    // Sekalian titipkan salinan TERENKRIPSI ke ≤3 kontak lain (custody.rs): tanpa itu
    // pengirim adalah SATU-SATUNYA sumber byte, jadi pengirim yang tak pernah online lagi =
    // file tak pernah sampai. Best-effort penuh — tak memengaruhi balasan di bawah.
    let queued = |reason: String| {
        // `name`/`mime` datang dari query string pemanggil — dipotong di custody.rs sebelum
        // disegel supaya header titipan tak bisa digelembungkan lewat nama file raksasa.
        crate::custody::spawn_replication(
            node.clone(),
            q.peer.clone(),
            id.clone(),
            q.name.clone(),
            mime.clone(),
        );
        Json(json!({
            "ok": false, "queued": true, "id": id, "size": body.len(), "reason": reason,
        }))
        .into_response()
    };

    let conn = match tokio::time::timeout(BLOB_DIAL_TIMEOUT, node.endpoint.connect(peer, BLOB_ALPN))
        .await
    {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => return queued(format!("connect: {e}")),
        Err(_) => return queued(format!("connect: timed out ({}s)", BLOB_DIAL_TIMEOUT.as_secs())),
    };
    let (mut send, mut recv) = match tokio::time::timeout(BLOB_DIAL_TIMEOUT, conn.open_bi()).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return queued(format!("open_bi: {e}")),
        Err(_) => return queued(format!("open_bi: timed out ({}s)", BLOB_DIAL_TIMEOUT.as_secs())),
    };

    let header = match serde_json::to_vec(&BlobHeader {
        name: q.name.clone(),
        mime: mime.clone(),
        size: body.len() as u64,
    }) {
        Ok(h) => h,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("encode header: {e}") })),
            )
                .into_response()
        }
    };
    let len_prefix = (header.len() as u32).to_le_bytes();
    if send.write_all(&len_prefix).await.is_err() || send.write_all(&header).await.is_err() {
        return queued("kirim header gagal".to_string());
    }

    let mut sent: u64 = 0;
    let mut next_progress = PROGRESS_EVERY;
    for chunk in body.chunks(CHUNK) {
        if send.write_all(chunk).await.is_err() {
            return queued("kirim body gagal".to_string());
        }
        sent += chunk.len() as u64;
        if sent >= next_progress {
            emit(
                &node.events,
                json!({
                    "type": "file-progress", "direction": "send", "peer": q.peer,
                    "sent": sent, "total": body.len(),
                }),
            );
            next_progress += PROGRESS_EVERY;
        }
    }
    let _ = send.finish();

    // Tak ada ack = byte belum tentu mendarat → perlakukan sama seperti peer tak terjangkau,
    // supaya penerima tetap punya jalan menarik byte-nya sendiri.
    if !matches!(recv.read_to_end(16).await, Ok(a) if a == b"ok") {
        return queued("tanpa ack".to_string());
    }

    Json(json!({ "ok": true, "queued": false, "size": body.len(), "id": id })).into_response()
}

/// `GET /blobs/{id}` — sajikan file masuk dari `incoming_dir` dengan content-type tersimpan.
/// `id` = sha256 hex aman (tolak '/', '..' via validasi hex ketat).
pub(crate) async fn get_blob(
    State(node): State<Node>,
    AxPath(id): AxPath<String>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&id) {
        return (StatusCode::BAD_REQUEST, "bad id").into_response();
    }
    match std::fs::read(node.incoming_dir.join(&id)) {
        Ok(bytes) => {
            // Sentuhan LRU — murni memori, nol I/O. Jalur ini dipanggil tiap kali browser
            // menggambar satu foto, jadi menulis sidecar di sini = satu tulis disk per render.
            crate::blob_store::note_access(&node.blob_atime, &id, now_ms());
            let mime = std::fs::read_to_string(node.incoming_dir.join(format!("{id}.mime")))
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "application/octet-stream".to_string());
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

// ── Status & pin direktori blob ────────────────────────────────────────────────────────

/// `GET /blobs/status` — sejajar `/custody/status`. Bukan kemewahan: tanpa ini besar direktori
/// hanya bisa dijawab `docker exec ls`, dan asersi e2e-nya jadi mustahil.
pub(crate) async fn blob_status(State(node): State<Node>) -> impl IntoResponse {
    let store = node.blobs.clone();
    let pinned = crate::blob_store::lock_pins(&node.blob_pins).len();
    let now = crate::util::now_ms();
    // Pengukuran yang GAGAL tak boleh terbaca sbg "direktori kosong" — `(0,0)` akan lolos hijau
    // di asersi "sudah tersapu", hijau yang berbohong (kesalahan yang sudah dibayar di custody).
    match tokio::task::spawn_blocking(move || store.status(now)).await {
        Ok((count, bytes, local_bytes)) => Json(json!({
            "ok": true,
            "count": count,
            "bytes": bytes,
            "cap": crate::blob_store::max_incoming_total_bytes(),
            "local_bytes": local_bytes,
            "local_cap": crate::blob_store::MAX_LOCAL_INCOMING_BYTES,
            "pinned": pinned,
            "ttl_secs": crate::blob_store::blob_ttl_secs(),
        }))
        .into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "gagal membaca direktori blob" })),
        )
            .into_response(),
    }
}

/// `GET /blobs/pins` — daftar id yang kebal sapu.
pub(crate) async fn list_blob_pins(State(node): State<Node>) -> impl IntoResponse {
    let pinned = crate::blob_store::lock_pins(&node.blob_pins).list();
    Json(json!({ "ok": true, "pinned": pinned }))
}

#[derive(Deserialize)]
pub(crate) struct SetBlobPinBody {
    pinned: bool,
}

/// `PUT /blobs/{id}/pin` — lapisan aplikasi menyatakan "jangan sapu id ini".
///
/// SENGAJA domain-netral: tak ada `reason`/`app`/`order_id`. Kernel tak boleh tahu bahwa id ini
/// artifact rilis, bukti bayar, atau lampiran chat — itu semantik plugin, dan tempatnya bukan
/// di sini. Mencabut pin TIDAK menghapus byte; ia cuma kembali jadi kandidat LRU/TTL.
pub(crate) async fn set_blob_pin(
    State(node): State<Node>,
    AxPath(id): AxPath<String>,
    Json(body): Json<SetBlobPinBody>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&id) {
        return bad_request("id bukan sha256 hex valid");
    }
    let changed = crate::blob_store::lock_pins(&node.blob_pins).set(&id, body.pinned);
    Json(json!({ "ok": true, "pinned": body.pinned, "changed": changed })).into_response()
}

// ── Pull byte file (store-and-forward "lite") ──────────────────────────────────────────

/// Handler ALPN sisi PEMILIK byte: layani permintaan tarik dari kontak dikenal.
#[derive(Clone)]
pub(crate) struct BlobPullProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for BlobPullProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobPullProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for BlobPullProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        // Bukti hidup inbound (kanal QUIC terautentikasi) — lihat liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate: layani tarik HANYA ke kontak dikenal (identitas koneksi terverifikasi iroh).
        if !self.node.contacts.lock().await.is_known(&from) {
            warn!(from = %from, "tolak pull: peminta bukan kontak dikenal");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = serve_pull(&self.node, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "layani pull gagal");
                break;
            }
        }
        Ok(())
    }
}

/// Baca id yg diminta → streaming byte dari `incoming_dir/{id}` bila ada.
async fn serve_pull(
    node: &Node,
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
) -> anyhow::Result<()> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf).await?;
    let id_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(id_len == 64, "id_len bukan 64 (sha256 hex)");
    let mut id_buf = vec![0u8; id_len];
    recv.read_exact(&mut id_buf).await?;
    let id = String::from_utf8(id_buf).unwrap_or_default();
    anyhow::ensure!(is_valid_blob_id(&id), "id tak valid");

    let path = node.incoming_dir.join(&id);
    // Streaming per-chunk (bukan baca-seluruh-file-ke-RAM) — footprint memori tetap ~CHUNK
    // walau file s.d. MAX_BLOB (64MB) & banyak pull konkuren.
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            let _ = send.write_all(b"0").await; // tak punya byte
            let _ = send.finish();
            return Ok(());
        }
    };
    let mime = tokio::fs::read_to_string(node.incoming_dir.join(format!("{id}.mime")))
        .await
        .unwrap_or_default();
    // Peer aktif menarik byte ini = bukti liveness sekuat browser membukanya. Tanpa sentuhan
    // di sini, blob yang justru paling berguna bagi jaringan malah turun ke dasar antrean LRU.
    crate::blob_store::note_access(&node.blob_atime, &id, now_ms());

    send.write_all(b"1").await?; // punya → kirim mime + body
    send.write_all(&(mime.len() as u32).to_le_bytes()).await?;
    send.write_all(mime.as_bytes()).await?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        send.write_all(&buf[..n]).await?;
    }
    let _ = send.finish();
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct PullBlobQuery {
    peer: String,
    id: String,
}

/// `POST /blobs/pull?peer=&id=` — pastikan byte `id` ada lokal; kalau belum, TARIK dari
/// `peer` (pemilik/pengirim asli) via BLOB_PULL_ALPN, verifikasi sha256, simpan ke
/// `incoming_dir`. `{ok:true, cached}` bila sudah ada; `BAD_GATEWAY` bila peer offline;
/// `{ok:false}` (404) bila peer tak punya byte itu.
pub(crate) async fn pull_blob(
    State(node): State<Node>,
    Query(q): Query<PullBlobQuery>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&q.id) {
        return bad_request("id bukan sha256 hex valid");
    }
    // Sudah ada lokal → tak perlu tarik.
    if node.incoming_dir.join(&q.id).exists() {
        return Json(json!({ "ok": true, "cached": true })).into_response();
    }
    // Byte yang SEDANG mendarat lewat jalur custody memegang kunci ini. Tanpa penghormatan
    // di sini, keduanya bisa selesai berbarengan dan memancarkan event `file` dua kali —
    // di DChat itu tampak sebagai pesan file dobel.
    // `ok:false` DISENGAJA: pemanggil (`blobs.js`) bercabang di `ok` saja, jadi `ok:true`
    // di sini akan menandai byte "ready" padahal ia belum ada → `fileUrl(id)` menunjuk 404.
    // Dgn `ok:false` gelembungnya tetap "menunggu", dan begitu jalur custody mendarat, event
    // `file` → `markReady` yang membalikkannya. Sepadan pola `queued` di `send_blob`.
    let _inflight = match crate::custody::InflightGuard::try_acquire(&node.blob_inflight, &q.id) {
        Some(g) => g,
        None => return Json(json!({ "ok": false, "pending": true })).into_response(),
    };
    let peer: EndpointId = match q.peer.parse() {
        Ok(p) => p,
        Err(_) => return bad_request("peer bukan endpoint_id valid"),
    };
    // Habis waktu = peer tak terjangkau → 502, bentuk body SAMA dgn kegagalan dial lain supaya
    // `pullFile` di FE tetap membacanya sebagai `unreachable` (bukan `absent` yg khusus 404).
    let dial_timeout = || {
        (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "error": format!("connect: timed out ({}s)", BLOB_DIAL_TIMEOUT.as_secs()),
            })),
        )
            .into_response()
    };
    let conn = match tokio::time::timeout(
        BLOB_DIAL_TIMEOUT,
        node.endpoint.connect(peer, BLOB_PULL_ALPN),
    )
    .await
    {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("connect: {e}") })),
            )
                .into_response()
        }
        Err(_) => return dial_timeout(),
    };
    let (mut send, mut recv) = match tokio::time::timeout(BLOB_DIAL_TIMEOUT, conn.open_bi()).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("open_bi: {e}") })),
            )
                .into_response()
        }
        Err(_) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": format!("open_bi: timed out ({}s)", BLOB_DIAL_TIMEOUT.as_secs()),
                })),
            )
                .into_response()
        }
    };

    // Kirim id yg diminta.
    let id_bytes = q.id.as_bytes();
    if send
        .write_all(&(id_bytes.len() as u32).to_le_bytes())
        .await
        .is_err()
        || send.write_all(id_bytes).await.is_err()
    {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "kirim id gagal" })),
        )
            .into_response();
    }
    let _ = send.finish();

    // Status byte (dgn timeout — cegah hang bila peer diam).
    let mut status = [0u8; 1];
    if !matches!(
        tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut status)).await,
        Ok(Ok(_))
    ) {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "baca status gagal/timeout" })),
        )
            .into_response();
    }
    if status[0] != b'1' {
        return (StatusCode::NOT_FOUND, Json(json!({ "ok": false }))).into_response();
    }

    // mime_len + mime (dgn timeout).
    let mut mlen = [0u8; 4];
    if !matches!(
        tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut mlen)).await,
        Ok(Ok(_))
    ) {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "baca mime_len gagal/timeout" })),
        )
            .into_response();
    }
    let mime_len = u32::from_le_bytes(mlen) as usize;
    if mime_len > MAX_HEADER {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "mime_len tak wajar" })),
        )
            .into_response();
    }
    let mut mime_buf = vec![0u8; mime_len];
    if mime_len > 0
        && !matches!(
            tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut mime_buf)).await,
            Ok(Ok(_))
        )
    {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "baca mime gagal/timeout" })),
        )
            .into_response();
    }
    let mime = String::from_utf8(mime_buf).unwrap_or_default();

    // Body → tmp, hash, verifikasi == id, rename.
    let tmp_path = node.incoming_dir.join(format!("{}.pull.tmp", next_ts()));
    let mut file = match tokio::fs::File::create(&tmp_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("buat tmp: {e}") })),
            )
                .into_response()
        }
    };
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = match tokio::time::timeout(PULL_READ_TIMEOUT, recv.read(&mut buf)).await {
            Ok(Ok(Some(n))) if n > 0 => n,
            Ok(Ok(_)) => break,
            Ok(Err(e)) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": format!("baca body: {e}") })),
                )
                    .into_response();
            }
            Err(_) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": "baca body timeout" })),
                )
                    .into_response();
            }
        };
        hasher.update(&buf[..n]);
        if file.write_all(&buf[..n]).await.is_err() {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "tulis tmp gagal" })),
            )
                .into_response();
        }
        received += n as u64;
        if received > MAX_BLOB as u64 {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return bad_request("byte melebihi batas MAX_BLOB");
        }
    }
    drop(file);

    // Verifikasi konten cocok dgn id yg diminta (content-addressed anti-tamper).
    let got = hex_digest(hasher.finalize().as_slice());
    if got != q.id {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return bad_request("hash byte tak cocok dgn id yg diminta");
    }
    let final_path = node.incoming_dir.join(&q.id);
    if final_path.exists() {
        let _ = tokio::fs::remove_file(&tmp_path).await;
    } else if let Err(e) = tokio::fs::rename(&tmp_path, &final_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("rename: {e}") })),
        )
            .into_response();
    }
    let _ = tokio::fs::write(
        node.incoming_dir.join(format!("{}.mime", q.id)),
        mime.as_bytes(),
    )
    .await;
    node.blobs.stamp(&q.id, BlobOrigin::Remote, now_ms());

    emit(
        &node.events,
        json!({
            "type": "file", "from": q.peer, "name": "", "mime": mime,
            "size": received, "id": q.id, "via": "pull",
        }),
    );
    Json(json!({ "ok": true, "size": received })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_digest_matches_known_sha256_vector() {
        let digest = Sha256::digest(b"");
        assert_eq!(
            hex_digest(digest.as_slice()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hex_digest_deterministic_for_same_content() {
        let a = hex_digest(Sha256::digest(b"halo dunia").as_slice());
        let b = hex_digest(Sha256::digest(b"halo dunia").as_slice());
        assert_eq!(a, b, "konten sama harus hasilkan id sama — dasar dedup");
    }

    #[test]
    fn hex_digest_differs_for_different_content() {
        let a = hex_digest(Sha256::digest(b"a").as_slice());
        let b = hex_digest(Sha256::digest(b"b").as_slice());
        assert_ne!(a, b);
    }

    #[test]
    fn blob_id_validation() {
        let valid = hex_digest(Sha256::digest(b"apa saja").as_slice());
        assert!(is_valid_blob_id(&valid));
        assert!(!is_valid_blob_id("123"));
        assert!(!is_valid_blob_id("../../etc/passwd"));
        assert!(!is_valid_blob_id(""));
    }

    #[test]
    fn blob_header_length_prefix_roundtrip() {
        let header = BlobHeader {
            name: "foto.png".into(),
            mime: "image/png".into(),
            size: 12345,
        };
        let json = serde_json::to_vec(&header).unwrap();
        let len_prefix = (json.len() as u32).to_le_bytes();
        let decoded_len = u32::from_le_bytes(len_prefix) as usize;
        assert_eq!(decoded_len, json.len());
        let parsed: BlobHeader = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.name, "foto.png");
        assert_eq!(parsed.mime, "image/png");
        assert_eq!(parsed.size, 12345);
    }

    #[test]
    fn blob_header_defaults_when_mime_and_size_missing() {
        let parsed: BlobHeader = serde_json::from_str(r#"{"name":"x.bin"}"#).unwrap();
        assert_eq!(parsed.name, "x.bin");
        assert_eq!(parsed.mime, "");
        assert_eq!(parsed.size, 0);
    }
}
