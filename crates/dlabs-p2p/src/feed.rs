//! `feed` pipe: append-only, content-addressed, fork-aware opaque shared state. The kernel stores hashed
//! events and exposes forks (same seq, different hash) but never picks a canonical one; only structural checks (hash+sig) and the trust gate.

use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::{Context, Result};
use axum::{
    extract::{Query, State},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::fabric::{ensure_subscribed, subscribed_as};
use crate::state::{Node, TopicMode};
use crate::util::{b64_decode, b64_encode, bad_request, emit, to_hex, verify_ed25519};

pub(crate) const FEED_SYNC_ALPN: &[u8] = b"dlabsos/p2p/feed-sync/0";

const MAX_FEED_ENVELOPE: usize = 8 * 1024 * 1024;
const MAX_FEED_PAYLOAD: usize = 400 * 1024;
const MAX_EVENTS_PER_SENDER: usize = 10_000;
const MAX_FEED_DISK_BYTES: u64 = 100 * 1024 * 1024;
const QUARANTINE_TTL_SECS: i64 = 24 * 3600;
const MAX_REPROCESS_ROUNDS: usize = 64;


#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FeedEvent {
    pub(crate) app: String,
    pub(crate) feed_id: String,
    pub(crate) event_id: String,
    #[serde(default)]
    pub(crate) refs: Vec<String>,
    pub(crate) seq: u64,
    pub(crate) payload: Vec<u8>,
    pub(crate) sender: String,
    pub(crate) signature: String,
}

/// Canonical bytes = app|feed_id|sorted(refs)|seq|payload|sender; content address and signing both derive from it.
fn canonical_bytes(app: &str, feed_id: &str, refs: &[String], seq: u64, payload: &[u8], sender: &str) -> Vec<u8> {
    let mut sorted = refs.to_vec();
    sorted.sort();
    let mut v = Vec::new();
    v.extend_from_slice(app.as_bytes());
    v.push(0);
    v.extend_from_slice(feed_id.as_bytes());
    v.push(0);
    for r in &sorted {
        v.extend_from_slice(r.as_bytes());
        v.push(b',');
    }
    v.push(0);
    v.extend_from_slice(&seq.to_le_bytes());
    v.push(0);
    v.extend_from_slice(payload);
    v.push(0);
    v.extend_from_slice(sender.as_bytes());
    v
}

fn compute_event_id(e: &FeedEvent) -> String {
    let cb = canonical_bytes(&e.app, &e.feed_id, &e.refs, e.seq, &e.payload, &e.sender);
    to_hex(&Sha256::digest(&cb))
}

fn verify_structural(e: &FeedEvent) -> Result<()> {
    anyhow::ensure!(compute_event_id(e) == e.event_id, "event_id != hash(isi)");
    let cb = canonical_bytes(&e.app, &e.feed_id, &e.refs, e.seq, &e.payload, &e.sender);
    anyhow::ensure!(verify_ed25519(&e.sender, &e.signature, &cb), "invalid signature");
    Ok(())
}


#[derive(Debug, Clone, Serialize)]
pub(crate) struct InvItem {
    pub(crate) event_id: String,
    pub(crate) refs: Vec<String>,
    pub(crate) seq: u64,
    pub(crate) sender: String,
}

pub(crate) struct FeedStore {
    root: PathBuf,
}

impl FeedStore {
    pub(crate) fn new(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&root).with_context(|| format!("create feed dir {root:?}"))?;
        Ok(Self { root })
    }

    fn feed_dir(&self, feed_id: &str) -> Option<PathBuf> {
        if feed_id.is_empty() || feed_id.contains('/') || feed_id.contains("..") {
            return None;
        }
        Some(self.root.join(feed_id))
    }

    /// Creates the feed directory even with no events; the persistent trace `resubscribe_missing_topics` scans after restart.
    pub(crate) fn ensure_feed(&self, feed_id: &str) {
        if let Some(dir) = self.feed_dir(feed_id) {
            let _ = std::fs::create_dir_all(dir);
        }
    }

    /// All feed_ids with a trace on disk (subdirectory names under `root`).
    pub(crate) fn list_feeds(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .collect()
    }

    fn event_path(&self, feed_id: &str, event_id: &str) -> Option<PathBuf> {
        if event_id.is_empty() || event_id.contains('/') || event_id.contains("..") {
            return None;
        }
        Some(self.feed_dir(feed_id)?.join(format!("{event_id}.json")))
    }

    fn quarantine_path(&self, feed_id: &str, event_id: &str) -> Option<PathBuf> {
        if event_id.is_empty() || event_id.contains('/') || event_id.contains("..") {
            return None;
        }
        Some(self.feed_dir(feed_id)?.join("_quarantine").join(format!("{event_id}.json")))
    }

    pub(crate) fn has(&self, feed_id: &str, event_id: &str) -> bool {
        self.event_path(feed_id, event_id).map(|p| p.exists()).unwrap_or(false)
    }

    fn insert(&self, e: &FeedEvent) -> Result<()> {
        let path = self.event_path(&e.feed_id, &e.event_id).context("invalid event_id/feed_id")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        crate::util::atomic_write(&path, &serde_json::to_vec(e)?).context("write feed event")?;
        Ok(())
    }

    pub(crate) fn get(&self, feed_id: &str, event_id: &str) -> Option<FeedEvent> {
        let path = self.event_path(feed_id, event_id)?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn all(&self, feed_id: &str) -> Vec<FeedEvent> {
        let Some(dir) = self.feed_dir(feed_id) else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<FeedEvent>(&b).ok())
            .collect()
    }

    pub(crate) fn inventory(&self, feed_id: &str) -> Vec<InvItem> {
        self.all(feed_id)
            .into_iter()
            .map(|e| InvItem {
                event_id: e.event_id,
                refs: e.refs,
                seq: e.seq,
                sender: e.sender,
            })
            .collect()
    }

    /// Heads = events not referenced by any other event (DAG frontier).
    pub(crate) fn heads(&self, feed_id: &str) -> Vec<InvItem> {
        let inv = self.inventory(feed_id);
        let referenced: HashSet<&String> = inv.iter().flat_map(|i| i.refs.iter()).collect();
        inv.iter().filter(|i| !referenced.contains(&i.event_id)).cloned().collect()
    }

    fn count_for_sender(&self, feed_id: &str, sender: &str) -> usize {
        self.all(feed_id).into_iter().filter(|e| e.sender == sender).count()
    }

    fn total_disk_bytes(&self, feed_id: &str) -> u64 {
        let Some(dir) = self.feed_dir(feed_id) else {
            return 0;
        };
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    fn quarantine(&self, e: &FeedEvent) -> Result<()> {
        let path = self.quarantine_path(&e.feed_id, &e.event_id).context("invalid event_id")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        #[derive(Serialize)]
        struct QEntry<'a> {
            event: &'a FeedEvent,
            quarantined_at: i64,
        }
        crate::util::atomic_write(
            &path,
            &serde_json::to_vec(&QEntry { event: e, quarantined_at: crate::util::now_ms() })?,
        )?;
        Ok(())
    }

    fn quarantined(&self, feed_id: &str) -> Vec<FeedEvent> {
        let Some(dir) = self.feed_dir(feed_id).map(|d| d.join("_quarantine")) else {
            return Vec::new();
        };
        #[derive(Deserialize)]
        struct QEntry {
            event: FeedEvent,
        }
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<QEntry>(&b).ok())
            .map(|q| q.event)
            .collect()
    }

    fn unquarantine(&self, feed_id: &str, event_id: &str) {
        if let Some(p) = self.quarantine_path(feed_id, event_id) {
            let _ = std::fs::remove_file(p);
        }
    }

    pub(crate) fn sweep_quarantine_expired(&self, now: i64) -> usize {
        let Ok(feeds) = std::fs::read_dir(&self.root) else {
            return 0;
        };
        let mut n = 0;
        #[derive(Deserialize)]
        struct QEntry {
            quarantined_at: i64,
        }
        for feed in feeds.flatten() {
            let qdir = feed.path().join("_quarantine");
            for entry in std::fs::read_dir(&qdir).into_iter().flatten().flatten() {
                let path = entry.path();
                let Ok(b) = std::fs::read(&path) else { continue };
                let Ok(q) = serde_json::from_slice::<QEntry>(&b) else {
                    continue;
                };
                if now - q.quarantined_at > QUARANTINE_TTL_SECS * 1000 {
                    let _ = std::fs::remove_file(&path);
                    n += 1;
                }
            }
        }
        n
    }
}


pub(crate) async fn ingest_gossip(node: &Node, feed_id: &str, content: &[u8]) {
    if !subscribed_as(node, feed_id, TopicMode::AppendFeed).await {
        return;
    }
    let Ok(e) = serde_json::from_slice::<FeedEvent>(content) else {
        return;
    };
    ingest_event(node, feed_id, e).await;
}

/// `true` if the event ended up in the main store (not quarantined or rejected).
async fn ingest_event(node: &Node, feed_id: &str, e: FeedEvent) -> bool {
    if e.feed_id != feed_id {
        return false;
    }
    if verify_structural(&e).is_err() {
        return false;
    }
    if node.feed_store.has(feed_id, &e.event_id) {
        return false; // dedupe alami by-hash (idempoten).
    }
    if !node.contacts.lock().await.is_known(&e.sender) {
        return false; // gerbang trust: sender wajib kontak dikenal.
    }
    if e.payload.len() > MAX_FEED_PAYLOAD {
        return false;
    }
    if node.feed_store.count_for_sender(feed_id, &e.sender) >= MAX_EVENTS_PER_SENDER {
        return false;
    }
    // Disk backpressure (append-only, so valid events are never evicted).
    if node.feed_store.total_disk_bytes(feed_id) >= MAX_FEED_DISK_BYTES {
        emit(&node.events, json!({ "type": "feed_full", "feed_id": feed_id }));
        return false;
    }

    // Unknown parent → quarantine; do not emit.
    let missing: Vec<&String> = e.refs.iter().filter(|r| !node.feed_store.has(feed_id, r)).collect();
    if !missing.is_empty() {
        let _ = node.feed_store.quarantine(&e);
        return false;
    }

    if let Err(err) = node.feed_store.insert(&e) {
        warn!(feed_id, error = %err, "feed: failed to store event");
        return false;
    }
    detect_and_emit_fork(node, feed_id, &e).await;
    emit(
        &node.events,
        json!({
            "type": "feed", "app": e.app, "feed_id": feed_id, "event_id": e.event_id,
            "refs": e.refs, "seq": e.seq, "sender": e.sender, "payload": b64_encode(&e.payload),
        }),
    );
    let event_id = e.event_id.clone();
    reprocess_quarantine(node, feed_id, &event_id).await;
    true
}

/// Children whose parent just arrived: retry ingest (bounded iterative worklist).
async fn reprocess_quarantine(node: &Node, feed_id: &str, _arrived: &str) {
    for _ in 0..MAX_REPROCESS_ROUNDS {
        let mut progressed = false;
        for q in node.feed_store.quarantined(feed_id) {
            if q.refs.iter().all(|r| node.feed_store.has(feed_id, r)) {
                node.feed_store.unquarantine(feed_id, &q.event_id);
                if Box::pin(ingest_event(node, feed_id, q)).await {
                    progressed = true;
                }
            }
        }
        if !progressed {
            break;
        }
    }
}

async fn detect_and_emit_fork(node: &Node, feed_id: &str, e: &FeedEvent) {
    for s in node.feed_store.inventory(feed_id) {
        if s.seq == e.seq && s.event_id != e.event_id {
            emit(
                &node.events,
                json!({ "type": "feed_fork", "feed_id": feed_id, "seq": e.seq, "a": e.event_id, "b": s.event_id }),
            );
        }
    }
}


#[derive(Serialize, Deserialize)]
struct HaveMsg {
    have: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct PushWantMsg {
    #[serde(default)]
    push: Vec<FeedEvent>,
    #[serde(default)]
    want: Vec<String>,
}

pub(crate) async fn sync_with_peer(node: &Node, feed_id: &str, peer: EndpointId) -> Result<()> {
    let have: Vec<String> = node.feed_store.inventory(feed_id).into_iter().map(|i| i.event_id).collect();

    let conn = node.endpoint.connect(peer, FEED_SYNC_ALPN).await.context("connect feed-sync")?;
    let (mut send, mut recv) = conn.open_bi().await.context("open_bi feed-sync")?;
    let mut head = feed_id.as_bytes().to_vec();
    head.push(b'\n');
    head.extend_from_slice(&serde_json::to_vec(&HaveMsg { have })?);
    let _ = send.write_all(&head).await;
    let _ = send.finish();

    let raw = recv.read_to_end(MAX_FEED_ENVELOPE).await.context("read feed-sync reply")?;
    let resp: PushWantMsg = serde_json::from_slice(&raw).context("parse push/want")?;
    for e in resp.push {
        ingest_event(node, feed_id, e).await;
    }
    // Fulfil the peer's `want` on the second stream.
    if !resp.want.is_empty() {
        let push: Vec<FeedEvent> = resp.want.iter().filter_map(|id| node.feed_store.get(feed_id, id)).collect();
        if let Ok((mut s2, mut r2)) = conn.open_bi().await {
            let _ = s2.write_all(&serde_json::to_vec(&PushWantMsg { push, want: vec![] })?).await;
            let _ = s2.finish();
            // Must wait for the peer to finish reading, otherwise `conn` drops and QUIC closes before the second stream is read, silently losing the push.
            // Old peers send no ack: the empty/failed read is swallowed on purpose.
            let _ = r2.read_to_end(64).await;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub(crate) struct FeedSyncProto {
    pub(crate) node: Node,
}
impl std::fmt::Debug for FeedSyncProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FeedSyncProto").finish_non_exhaustive()
    }
}
impl iroh::protocol::ProtocolHandler for FeedSyncProto {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        // stream 1: receive {feed_id}\n{have}, reply {push, want}.
        if let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Ok(data) = recv.read_to_end(MAX_FEED_ENVELOPE).await {
                if let Some(nl) = data.iter().position(|b| *b == b'\n') {
                    let feed_id = String::from_utf8_lossy(&data[..nl]).to_string();
                    if subscribed_as(&self.node, &feed_id, TopicMode::AppendFeed).await {
                        // Record this peer's interest in the feed, giving a directed push target for events too big for a gossip frame.
                        crate::fabric::remember_topic_members(
                            &self.node,
                            &feed_id,
                            std::iter::once(conn.remote_id().to_string()),
                        )
                        .await;
                        if let Ok(hm) = serde_json::from_slice::<HaveMsg>(&data[nl + 1..]) {
                            let their: HashSet<String> = hm.have.into_iter().collect();
                            let inv = self.node.feed_store.inventory(&feed_id);
                            let push: Vec<FeedEvent> = inv
                                .iter()
                                .filter(|i| !their.contains(&i.event_id))
                                .filter_map(|i| self.node.feed_store.get(&feed_id, &i.event_id))
                                .collect();
                            let mine: HashSet<String> = inv.iter().map(|i| i.event_id.clone()).collect();
                            let want: Vec<String> = their.into_iter().filter(|id| !mine.contains(id)).collect();
                            let _ = send.write_all(&serde_json::to_vec(&PushWantMsg { push, want }).unwrap_or_default()).await;
                            let _ = send.finish();

                            // stream 2: receive the push for our `want`.
                            if let Ok((mut send2, mut recv2)) = conn.accept_bi().await {
                                if let Ok(d2) = recv2.read_to_end(MAX_FEED_ENVELOPE).await {
                                    if let Ok(pm) = serde_json::from_slice::<PushWantMsg>(&d2) {
                                        for e in pm.push {
                                            ingest_event(&self.node, &feed_id, e).await;
                                        }
                                    }
                                }
                                // Ack: holds the sender until we finish processing (see `sync_with_peer`).
                                let _ = send2.write_all(b"ok").await;
                                let _ = send2.finish();
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}


#[derive(Deserialize)]
pub(crate) struct FeedSubscribeReq {
    feed_id: String,
    #[serde(default)]
    members: Vec<String>,
}

pub(crate) async fn feed_subscribe(State(node): State<Node>, Json(req): Json<FeedSubscribeReq>) -> impl IntoResponse {
    let bootstrap: Vec<EndpointId> = req.members.iter().filter_map(|m| m.parse().ok()).collect();
    // Leave a disk trace BEFORE subscribing so even a never-fed subscription survives restart.
    node.feed_store.ensure_feed(&req.feed_id);
    match ensure_subscribed(&node, &req.feed_id, TopicMode::AppendFeed, bootstrap).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct FeedAppendReq {
    feed_id: String,
    app: String,
    /// base64 opaque bytes.
    payload: String,
    #[serde(default)]
    refs: Vec<String>,
}

/// `POST /feed/append` — builds the FeedEvent (seq derived from refs/heads), signs, ingests locally, broadcasts; returns `{event_id, seq}`.
pub(crate) async fn feed_append(State(node): State<Node>, Json(req): Json<FeedAppendReq>) -> impl IntoResponse {
    let Some(payload) = b64_decode(&req.payload) else {
        return bad_request("payload is not valid base64");
    };
    if payload.len() > MAX_FEED_PAYLOAD {
        return bad_request("payload too large");
    }
    // refs default to current heads; seq = max(parent.seq)+1.
    let (refs, seq) = {
        let inv = node.feed_store.inventory(&req.feed_id);
        let refs = if req.refs.is_empty() {
            node.feed_store.heads(&req.feed_id).into_iter().map(|i| i.event_id).collect::<Vec<_>>()
        } else {
            req.refs.clone()
        };
        let seq = refs
            .iter()
            .filter_map(|r| inv.iter().find(|i| &i.event_id == r).map(|i| i.seq))
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        (refs, seq)
    };

    let sender = node.self_id.clone();
    let cb = canonical_bytes(&req.app, &req.feed_id, &refs, seq, &payload, &sender);
    let event_id = to_hex(&Sha256::digest(&cb));
    let signature = to_hex(&node.endpoint.secret_key().sign(&cb).to_bytes());
    let event = FeedEvent {
        app: req.app,
        feed_id: req.feed_id.clone(),
        event_id: event_id.clone(),
        refs,
        seq,
        payload,
        sender,
        signature,
    };

    if !ingest_event(&node, &req.feed_id, event.clone()).await {
        return bad_request("event rejected on local ingest (check subscribe/contact/quota)");
    }
    // Broadcast to the feed_id gossip topic.
    let sender_ch = {
        let topics = node.topics.lock().await;
        match topics.get(&req.feed_id) {
            Some((s, TopicMode::AppendFeed, _)) => Some(s.clone()),
            _ => None,
        }
    };
    // `broadcast: false` = stored locally but not propagated (topic not subscribed); the field must be explicit or a failed broadcast would report a plain `{"ok":true}`.
    let broadcast = match sender_ch {
        Some(ch) => {
            match serde_json::to_vec(&event) {
                // Over-limit envelopes break neighbor connections (see `doc.rs`) and MAX_FEED_PAYLOAD is ~100× the wire limit, so push via the feed-sync ALPN instead of broadcasting.
                Ok(bytes) if bytes.len() >= crate::fabric::GOSSIP_PAYLOAD_LIMIT => {
                    warn!(
                        feed_id = %req.feed_id, seq, size = bytes.len(),
                        limit = crate::fabric::GOSSIP_PAYLOAD_LIMIT,
                        "event feed melewati batas frame gossip — broadcast dilewati, colek + dorong lewat feed-sync"
                    );
                    // The nudge propagates swarm-wide, the directed push reaches ≤8 known peers; see `fabric::broadcast_sentinel`. Generation = `event_id` (already a hash).
                    crate::fabric::broadcast_sentinel(
                        &node,
                        &req.feed_id,
                        TopicMode::AppendFeed,
                        &event_id,
                    )
                    .await;
                    crate::fabric::resync_topic(
                        &node,
                        &req.feed_id,
                        TopicMode::AppendFeed,
                        crate::fabric::ResyncReason::Dorongan,
                    )
                    .await;
                }
                Ok(bytes) => {
                    if let Err(e) = ch.broadcast(Bytes::from(bytes)).await {
                        warn!(feed_id = %req.feed_id, seq, error = %e, "feed event broadcast failed");
                    }
                }
                Err(e) => warn!(feed_id = %req.feed_id, seq, error = %e, "feed event serialization failed"),
            }
            true
        }
        None => {
            warn!(feed_id = %req.feed_id, seq, "feed append WITHOUT broadcast — topic not subscribed");
            false
        }
    };
    info!(feed_id = %req.feed_id, seq, broadcast, "feed append ok");
    Json(json!({ "ok": true, "event_id": event_id, "seq": seq, "broadcast": broadcast }))
        .into_response()
}

pub(crate) async fn feed_append_internal(
    node: &Node,
    app: &str,
    feed_id: &str,
    payload: &[u8],
    refs: &[String],
) -> anyhow::Result<String> {
    if payload.len() > MAX_FEED_PAYLOAD {
        anyhow::bail!("payload too large");
    }
    let (refs, seq) = {
        let inv = node.feed_store.inventory(feed_id);
        let refs = if refs.is_empty() {
            node.feed_store.heads(feed_id).into_iter().map(|i| i.event_id).collect::<Vec<_>>()
        } else {
            refs.to_vec()
        };
        let seq = refs
            .iter()
            .filter_map(|r| inv.iter().find(|i| &i.event_id == r).map(|i| i.seq))
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        (refs, seq)
    };

    let sender = node.self_id.clone();
    let cb = canonical_bytes(app, feed_id, &refs, seq, payload, &sender);
    let event_id = to_hex(&Sha256::digest(&cb));
    let signature = to_hex(&node.endpoint.secret_key().sign(&cb).to_bytes());
    let event = FeedEvent {
        app: app.to_string(),
        feed_id: feed_id.to_string(),
        event_id: event_id.clone(),
        refs,
        seq,
        payload: payload.to_vec(),
        sender,
        signature,
    };

    if !ingest_event(node, feed_id, event.clone()).await {
        anyhow::bail!("event rejected on local ingest");
    }

    let sender_ch = {
        let topics = node.topics.lock().await;
        match topics.get(feed_id) {
            Some((s, TopicMode::AppendFeed, _)) => Some(s.clone()),
            _ => None,
        }
    };
    if let Some(ch) = sender_ch {
        if let Ok(bytes) = serde_json::to_vec(&event) {
            let _ = ch.broadcast(bytes.into()).await;
        }
    }
    Ok(event_id)
}

#[derive(Deserialize)]
pub(crate) struct FeedIdQuery {
    feed_id: String,
}

pub(crate) async fn feed_inventory(State(node): State<Node>, Query(q): Query<FeedIdQuery>) -> impl IntoResponse {
    Json(json!({ "events": node.feed_store.inventory(&q.feed_id) }))
}

#[derive(Deserialize)]
pub(crate) struct FeedGetQuery {
    feed_id: String,
    event_id: String,
}

pub(crate) async fn feed_get(State(node): State<Node>, Query(q): Query<FeedGetQuery>) -> impl IntoResponse {
    match node.feed_store.get(&q.feed_id, &q.event_id) {
        Some(e) => Json(json!({
            "app": e.app, "feed_id": e.feed_id, "event_id": e.event_id, "refs": e.refs,
            "seq": e.seq, "sender": e.sender, "payload": b64_encode(&e.payload),
        }))
        .into_response(),
        None => bad_request("event not found"),
    }
}

pub(crate) async fn feed_heads(State(node): State<Node>, Query(q): Query<FeedIdQuery>) -> impl IntoResponse {
    Json(json!({ "heads": node.feed_store.heads(&q.feed_id) }))
}

pub(crate) async fn feed_status(State(node): State<Node>, Query(q): Query<FeedIdQuery>) -> impl IntoResponse {
    Json(json!({
        "count": node.feed_store.inventory(&q.feed_id).len(),
        "disk_bytes": node.feed_store.total_disk_bytes(&q.feed_id),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id_key: &iroh::SecretKey, feed_id: &str, refs: Vec<String>, seq: u64, payload: &[u8]) -> FeedEvent {
        let sender = id_key.public().to_string();
        let cb = canonical_bytes("dwallet", feed_id, &refs, seq, payload, &sender);
        let event_id = to_hex(&Sha256::digest(&cb));
        let signature = to_hex(&id_key.sign(&cb).to_bytes());
        FeedEvent { app: "dwallet".into(), feed_id: feed_id.into(), event_id, refs, seq, payload: payload.to_vec(), sender, signature }
    }

    #[test]
    fn structural_verify_and_tamper() {
        let k = iroh::SecretKey::generate();
        let mut e = ev(&k, &"f".repeat(64), vec![], 0, b"hello");
        assert!(verify_structural(&e).is_ok());
        e.payload[0] ^= 0xff; // event_id no longer matches
        assert!(verify_structural(&e).is_err());
    }

    #[test]
    fn store_insert_get_inventory_heads() {
        let dir = std::env::temp_dir().join(format!("p2pd-feed-{}", std::process::id()));
        let store = FeedStore::new(dir.clone()).unwrap();
        let k = iroh::SecretKey::generate();
        let fid = "a".repeat(64);
        let e0 = ev(&k, &fid, vec![], 0, b"g0");
        store.insert(&e0).unwrap();
        let e1 = ev(&k, &fid, vec![e0.event_id.clone()], 1, b"g1");
        store.insert(&e1).unwrap();

        assert!(store.has(&fid, &e0.event_id));
        assert_eq!(store.inventory(&fid).len(), 2);
        let heads = store.heads(&fid);
        assert_eq!(heads.len(), 1, "only e1 is a head");
        assert_eq!(heads[0].event_id, e1.event_id);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The disk trace is the only way a feed subscription survives a daemon restart, even before any event arrives.
    #[test]
    fn ensure_feed_creates_scannable_trail() {
        let dir = std::env::temp_dir().join(format!("p2pd-feedlist-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = FeedStore::new(dir.clone()).unwrap();
        assert!(store.list_feeds().is_empty());

        let kosong = "b".repeat(64);
        store.ensure_feed(&kosong);
        assert_eq!(store.list_feeds(), vec![kosong.clone()], "feed without events stays listed");

        // An invalid feed_id must not create a directory (traversal guard `feed_dir`).
        store.ensure_feed("../nakal");
        assert_eq!(store.list_feeds(), vec![kosong]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
