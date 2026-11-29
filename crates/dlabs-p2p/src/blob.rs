//! Opaque 1:1 file transfer over iroh QUIC: authenticated channel (`remote_id()`), "known contact" gating (`ContactStore::is_known`), sha256 content-addressed storage.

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

pub(crate) const BLOB_ALPN: &[u8] = b"dlabsos/p2p/blob/1";
/// Byte PULL ALPN, the store-and-forward "lite" complement: the sender always keeps a local copy, so an offline receiver can pull later without a relay.
/// Wire (requester->owner): `[u32 LE id_len][id ascii-hex]`; reply: `[1 byte status: b'1' present / b'0' absent]`, then if present `[u32 LE mime_len][mime][body stream per-chunk]`.
pub(crate) const BLOB_PULL_ALPN: &[u8] = b"dlabsos/p2p/blob-pull/0";
/// Body size limit (also used by `DefaultBodyLimit` in the router).
pub(crate) const MAX_BLOB: usize = 64 * 1024 * 1024;
/// Stream read/write chunk: large enough for throughput, small enough for memory footprint.
const CHUNK: usize = 256 * 1024;
/// Progress emit interval (bytes), to avoid flooding SSE per chunk.
const PROGRESS_EVERY: u64 = 1024 * 1024;
/// JSON header limit, a sanity guard before allocation.
const MAX_HEADER: usize = 64 * 1024;
/// Per-operation read timeout when PULLING bytes, so an HTTP worker cannot hang forever on a silent peer.
const PULL_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for OPENING a connection (dial + open_bi) on the blob path; a dead peer otherwise hangs > 4 minutes until iroh gives up.
/// Looser than the mailbox `DIRECT_DIAL_TIMEOUT` because blobs have no relay fallback.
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

/// A valid `id` is sha256 hex, 64 chars, which also rejects path traversal. The single definition of a legit blob id; `blob_store` reuses it so sidecar naming and the pin gate cannot diverge.
pub(crate) fn is_valid_blob_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone)]
pub(crate) struct BlobProto {
    pub(crate) node: Node,
}

// ProtocolHandler requires Debug; daemon state need not be printed.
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
        // Inbound proof of life (authenticated QUIC channel); see liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate BEFORE reading the body: accept files only from known contacts (connection identity verified by iroh). Strangers are dropped silently.
        if !self.node.contacts.lock().await.is_known(&from) {
            warn!(from = %from, "file rejected: sender is not a known contact");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = receive_one(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "file transfer failed midway");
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
        "implausible header_len"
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
            Ok(_) => break, // None = FIN, stream finished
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
            anyhow::bail!("file exceeds the {MAX_BLOB}-byte limit");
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
        // Dedup: identical content (same hash) is already stored, drop the duplicate.
        let _ = tokio::fs::remove_file(&tmp_path).await;
    } else {
        tokio::fs::rename(&tmp_path, &final_path).await?;
    }
    let mime_path = node.incoming_dir.join(format!("{id}.mime"));
    let _ = tokio::fs::write(&mime_path, meta.mime.as_bytes()).await;
    // Stamp AFTER the bytes are in their final place (pattern of `CustodyStore::commit`) so half-made entries are never visible to bookkeeping.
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

/// `POST /blobs?peer=&name=&mime=` — the browser uploads bytes to the local daemon, which streams them per chunk to `peer` over BLOB_ALPN and waits for the ack.
/// Bytes are ALWAYS stored locally first, THEN dialed: an unreachable peer replies `200 {ok:false, queued:true, id}` so the caller keeps an id and the receiver pulls later via `/blobs/pull`.
pub(crate) async fn send_blob(
    State(node): State<Node>,
    Query(q): Query<SendBlobQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let peer: EndpointId = match q.peer.parse() {
        Ok(p) => p,
        Err(_) => return bad_request("peer is not a valid endpoint_id"),
    };

    let mime = if q.mime.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        q.mime.clone()
    };

    // Local copy + blob id (content-addressed sha256): the sender can serve `fileUrl(id)` after reload, the caller can record file metadata by id, and it becomes the byte source for BLOB_PULL_ALPN.
    let id = hex_digest(Sha256::digest(&body).as_slice());
    let final_path = node.incoming_dir.join(&id);
    if !final_path.exists() {
        let _ = std::fs::write(&final_path, &body);
    }
    let _ = std::fs::write(node.incoming_dir.join(format!("{id}.mime")), mime.as_bytes());
    // `Local`: we uploaded it, so we are the pull source for receivers; that makes it LRU/TTL-immune (and gives it its own cap).
    node.blobs.stamp(&id, BlobOrigin::Local, now_ms());

    // Bytes are safe on disk, so any transport failure below is "queued", not failed.
    // Also deposit an ENCRYPTED copy with up to 3 other contacts (custody.rs); best-effort, it does not affect the reply.
    let queued = |reason: String| {
        // `name`/`mime` come from the caller's query string; custody.rs truncates them before sealing so the deposit header cannot be inflated.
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
        return queued("sending header failed".to_string());
    }

    let mut sent: u64 = 0;
    let mut next_progress = PROGRESS_EVERY;
    for chunk in body.chunks(CHUNK) {
        if send.write_all(chunk).await.is_err() {
            return queued("sending body failed".to_string());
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

    // No ack means the bytes may not have landed: treat as unreachable so the receiver can still pull.
    if !matches!(recv.read_to_end(16).await, Ok(a) if a == b"ok") {
        return queued("no ack".to_string());
    }

    Json(json!({ "ok": true, "queued": false, "size": body.len(), "id": id })).into_response()
}

/// `GET /blobs/{id}` — serve an incoming file from `incoming_dir` with its stored content-type.
pub(crate) async fn get_blob(
    State(node): State<Node>,
    AxPath(id): AxPath<String>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&id) {
        return (StatusCode::BAD_REQUEST, "bad id").into_response();
    }
    match std::fs::read(node.incoming_dir.join(&id)) {
        Ok(bytes) => {
            // LRU touch: memory only, zero I/O; this runs on every image render, so a sidecar write here would be one disk write per render.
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


/// `GET /blobs/status`, parallel to `/custody/status`; without it the directory size can only be guessed.
pub(crate) async fn blob_status(State(node): State<Node>) -> impl IntoResponse {
    let store = node.blobs.clone();
    let pinned = crate::blob_store::lock_pins(&node.blob_pins).len();
    let now = crate::util::now_ms();
    // A FAILED measurement must not read as an empty directory: `(0,0)` would pass "already swept" assertions falsely.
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
            Json(json!({ "ok": false, "error": "failed to read blob directory" })),
        )
            .into_response(),
    }
}

/// `GET /blobs/pins` — ids immune to sweeping.
pub(crate) async fn list_blob_pins(State(node): State<Node>) -> impl IntoResponse {
    let pinned = crate::blob_store::lock_pins(&node.blob_pins).list();
    Json(json!({ "ok": true, "pinned": pinned }))
}

#[derive(Deserialize)]
pub(crate) struct SetBlobPinBody {
    pinned: bool,
}

/// `PUT /blobs/{id}/pin` — the app layer declares "do not sweep this id".
/// Domain-neutral on purpose (no `reason`/`app`/`order_id`). Unpinning does not delete bytes; it only returns the blob to LRU/TTL candidacy.
pub(crate) async fn set_blob_pin(
    State(node): State<Node>,
    AxPath(id): AxPath<String>,
    Json(body): Json<SetBlobPinBody>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&id) {
        return bad_request("id is not valid sha256 hex");
    }
    let changed = crate::blob_store::lock_pins(&node.blob_pins).set(&id, body.pinned);
    Json(json!({ "ok": true, "pinned": body.pinned, "changed": changed })).into_response()
}


/// ALPN handler on the byte OWNER side: serve pull requests from known contacts.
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
        // Inbound proof of life (authenticated QUIC channel); see liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate: serve pulls ONLY to known contacts (connection identity verified by iroh).
        if !self.node.contacts.lock().await.is_known(&from) {
            warn!(from = %from, "pull rejected: requester is not a known contact");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = serve_pull(&self.node, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "serving pull failed");
                break;
            }
        }
        Ok(())
    }
}

/// Read the requested id, then stream bytes from `incoming_dir/{id}` if present.
async fn serve_pull(
    node: &Node,
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
) -> anyhow::Result<()> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf).await?;
    let id_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(id_len == 64, "id_len is not 64 (sha256 hex)");
    let mut id_buf = vec![0u8; id_len];
    recv.read_exact(&mut id_buf).await?;
    let id = String::from_utf8(id_buf).unwrap_or_default();
    anyhow::ensure!(is_valid_blob_id(&id), "invalid id");

    let path = node.incoming_dir.join(&id);
    // Per-chunk streaming (not whole-file-in-RAM): memory stays ~CHUNK for files up to MAX_BLOB and many concurrent pulls.
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            let _ = send.write_all(b"0").await; // no bytes
            let _ = send.finish();
            return Ok(());
        }
    };
    let mime = tokio::fs::read_to_string(node.incoming_dir.join(format!("{id}.mime")))
        .await
        .unwrap_or_default();
    // A peer actively pulling these bytes is as strong a liveness proof as a browser opening them; without a touch the most useful blob sinks in the LRU queue.
    crate::blob_store::note_access(&node.blob_atime, &id, now_ms());

    send.write_all(b"1").await?; // present: send mime + body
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

/// `POST /blobs/pull?peer=&id=` — ensure bytes `id` exist locally; if not, PULL from `peer` over BLOB_PULL_ALPN, verify sha256 and store in `incoming_dir`.
/// `{ok:true, cached}` if already present; `BAD_GATEWAY` if the peer is offline; `{ok:false}` (404) if the peer lacks the bytes.
pub(crate) async fn pull_blob(
    State(node): State<Node>,
    Query(q): Query<PullBlobQuery>,
) -> impl IntoResponse {
    if !is_valid_blob_id(&q.id) {
        return bad_request("id is not valid sha256 hex");
    }
    // Already local: no pull needed.
    if node.incoming_dir.join(&q.id).exists() {
        return Json(json!({ "ok": true, "cached": true })).into_response();
    }
    // Bytes landing through the custody path hold this lock; without respecting it both could finish together and emit the `file` event twice (a duplicate file message in DChat).
    // `ok:false` is deliberate: the caller (`blobs.js`) branches on `ok` only, so `ok:true` would mark bytes "ready" while `fileUrl(id)` still 404s; the custody `file` event -> `markReady` flips it later. Same pattern as `queued` in `send_blob`.
    let _inflight = match crate::custody::InflightGuard::try_acquire(&node.blob_inflight, &q.id) {
        Some(g) => g,
        None => return Json(json!({ "ok": false, "pending": true })).into_response(),
    };
    let peer: EndpointId = match q.peer.parse() {
        Ok(p) => p,
        Err(_) => return bad_request("peer is not a valid endpoint_id"),
    };
    // Timeout means unreachable: 502 with the SAME body shape as other dial failures so the FE `pullFile` still reads it as `unreachable` (not the 404-specific `absent`).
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

    // Send the requested id.
    let id_bytes = q.id.as_bytes();
    if send
        .write_all(&(id_bytes.len() as u32).to_le_bytes())
        .await
        .is_err()
        || send.write_all(id_bytes).await.is_err()
    {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "sending id failed" })),
        )
            .into_response();
    }
    let _ = send.finish();

    // Status byte (with timeout, so a silent peer cannot hang us).
    let mut status = [0u8; 1];
    if !matches!(
        tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut status)).await,
        Ok(Ok(_))
    ) {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "reading status failed/timed out" })),
        )
            .into_response();
    }
    if status[0] != b'1' {
        return (StatusCode::NOT_FOUND, Json(json!({ "ok": false }))).into_response();
    }

    // mime_len + mime (with timeout).
    let mut mlen = [0u8; 4];
    if !matches!(
        tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut mlen)).await,
        Ok(Ok(_))
    ) {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "reading mime_len failed/timed out" })),
        )
            .into_response();
    }
    let mime_len = u32::from_le_bytes(mlen) as usize;
    if mime_len > MAX_HEADER {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "implausible mime_len" })),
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
            Json(json!({ "error": "reading mime failed/timed out" })),
        )
            .into_response();
    }
    let mime = String::from_utf8(mime_buf).unwrap_or_default();

    // Body -> tmp, hash, verify == id, rename.
    let tmp_path = node.incoming_dir.join(format!("{}.pull.tmp", next_ts()));
    let mut file = match tokio::fs::File::create(&tmp_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("create tmp: {e}") })),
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
                    Json(json!({ "error": format!("read body: {e}") })),
                )
                    .into_response();
            }
            Err(_) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": "reading body timed out" })),
                )
                    .into_response();
            }
        };
        hasher.update(&buf[..n]);
        if file.write_all(&buf[..n]).await.is_err() {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "writing tmp failed" })),
            )
                .into_response();
        }
        received += n as u64;
        if received > MAX_BLOB as u64 {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return bad_request("bytes exceed the MAX_BLOB limit");
        }
    }
    drop(file);

    // Verify the content matches the requested id (content-addressed, tamper-proof).
    let got = hex_digest(hasher.finalize().as_slice());
    if got != q.id {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return bad_request("byte hash does not match the requested id");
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

/// Stores bytes locally under their sha256 with the given mime, no network; used by a package that produces a blob.
pub(crate) fn blob_put_local_internal(node: &Node, mime: &str, body: &[u8]) -> anyhow::Result<String> {
    if body.len() > MAX_BLOB {
        anyhow::bail!("bytes exceed the MAX_BLOB limit");
    }
    let id = hex_digest(Sha256::digest(body).as_slice());
    let final_path = node.incoming_dir.join(&id);
    if !final_path.exists() {
        std::fs::write(&final_path, body)?;
    }
    let mime_str = if mime.trim().is_empty() { "application/octet-stream" } else { mime.trim() };
    std::fs::write(node.incoming_dir.join(format!("{id}.mime")), mime_str.as_bytes())?;
    node.blobs.stamp(&id, BlobOrigin::Local, now_ms());
    Ok(id)
}

pub(crate) async fn blob_send_internal(
    node: &Node,
    peer_str: &str,
    mime: &str,
    body: bytes::Bytes,
) -> anyhow::Result<String> {
    use anyhow::Context;
    let peer: EndpointId = peer_str.parse().context("invalid peer endpoint_id")?;
    let id = hex_digest(Sha256::digest(&body).as_slice());
    let final_path = node.incoming_dir.join(&id);
    if !final_path.exists() {
        let _ = std::fs::write(&final_path, &body);
    }
    let mime_str = if mime.trim().is_empty() {
        "application/octet-stream"
    } else {
        mime
    };
    let _ = std::fs::write(node.incoming_dir.join(format!("{id}.mime")), mime_str.as_bytes());
    node.blobs.stamp(&id, BlobOrigin::Local, now_ms());

    // Best-effort send
    if let Ok(Ok(conn)) = tokio::time::timeout(BLOB_DIAL_TIMEOUT, node.endpoint.connect(peer, BLOB_ALPN)).await {
        if let Ok(Ok((mut send, mut recv))) = tokio::time::timeout(BLOB_DIAL_TIMEOUT, conn.open_bi()).await {
            let header = serde_json::to_vec(&BlobHeader {
                name: String::new(),
                mime: mime_str.to_string(),
                size: body.len() as u64,
            })?;
            let header_len = (header.len() as u32).to_be_bytes();
            let _ = send.write_all(&header_len).await;
            let _ = send.write_all(&header).await;
            let _ = send.write_all(&body).await;
            let _ = send.finish();
            let mut ack = [0u8; 2];
            let _ = tokio::time::timeout(std::time::Duration::from_secs(30), recv.read_exact(&mut ack)).await;
        }
    } else {
        crate::custody::spawn_replication(
            node.clone(),
            peer_str.to_string(),
            id.clone(),
            String::new(),
            mime_str.to_string(),
        );
    }
    Ok(id)
}

pub(crate) async fn blob_pull_internal(node: &Node, peer_str: &str, id: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    if !is_valid_blob_id(id) {
        anyhow::bail!("id is not valid sha256 hex");
    }
    if node.incoming_dir.join(id).exists() {
        return Ok(());
    }
    let peer: EndpointId = peer_str.parse().context("invalid peer endpoint_id")?;
    let conn = tokio::time::timeout(BLOB_DIAL_TIMEOUT, node.endpoint.connect(peer, BLOB_PULL_ALPN))
        .await
        .context("connect timeout")??;
    let (mut send, mut recv) = tokio::time::timeout(BLOB_DIAL_TIMEOUT, conn.open_bi())
        .await
        .context("open_bi timeout")??;
    let id_bytes = id.as_bytes();
    send.write_all(&(id_bytes.len() as u32).to_le_bytes()).await?;
    send.write_all(id_bytes).await?;
    send.finish()?;

    let mut status = [0u8; 1];
    tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut status))
        .await
        .context("timeout reading status")??;
    if status[0] != b'1' {
        anyhow::bail!("peer returned status not found");
    }

    let mut mlen = [0u8; 4];
    tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut mlen))
        .await
        .context("timeout reading mime len")??;
    let mime_len = u32::from_le_bytes(mlen) as usize;
    let mut mime_buf = vec![0u8; mime_len];
    if mime_len > 0 {
        tokio::time::timeout(PULL_READ_TIMEOUT, recv.read_exact(&mut mime_buf))
            .await
            .context("timeout reading mime")??;
    }
    let mime = String::from_utf8(mime_buf).unwrap_or_default();

    let tmp_path = node.incoming_dir.join(format!("{}.pull.tmp", next_ts()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = match tokio::time::timeout(PULL_READ_TIMEOUT, recv.read(&mut buf)).await {
            Ok(Ok(Some(n))) if n > 0 => n,
            Ok(Ok(_)) => break,
            Ok(Err(e)) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Err(e.into());
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Err(e.into());
            }
        };
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).await?;
    }
    drop(file);

    let got = hex_digest(hasher.finalize().as_slice());
    if got != id {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        anyhow::bail!("byte hash does not match requested id");
    }
    let final_path = node.incoming_dir.join(id);
    if !final_path.exists() {
        tokio::fs::rename(&tmp_path, &final_path).await?;
    } else {
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }
    let _ = tokio::fs::write(node.incoming_dir.join(format!("{id}.mime")), mime.as_bytes()).await;
    node.blobs.stamp(id, BlobOrigin::Remote, now_ms());
    Ok(())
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
        assert_eq!(a, b, "same content must yield the same id: the basis of dedup");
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
