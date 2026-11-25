//! `Node`: kernel state shared by all HTTP handlers and ALPN protocols. Generic fields only
//! (transport, presence, crypto, per-pipe stores); no domain fields.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use iroh::Endpoint;
use iroh_gossip::{api::GossipSender, net::Gossip};
use serde::Serialize;
use tokio::sync::{broadcast, Mutex, Semaphore};
use x25519_dalek::StaticSecret;

use crate::contacts::ContactStore;
use crate::doc::DocStore;
use crate::feed::FeedStore;
use crate::mailbox::{MailboxInboxStore, MailboxOutboxStore, SeenSet};
use crate::pins::PinStore;
use crate::trust::TrustStore;

/// Transport reconciliation/persistence mode, chosen by the CALLER on subscribe; domain-orthogonal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TopicMode {
    /// Opaque ephemeral broadcast; not persisted, no catch-up.
    Ephemeral,
    /// Opaque LWW-CRDT shared state (Automerge); full-snapshot merge catch-up.
    MergeDoc,
    /// Append-only content-addressed fork-aware shared state; inventory catch-up.
    AppendFeed,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct NeighborInfo {
    pub(crate) endpoint_id: String,
    pub(crate) name: Option<String>,
    pub(crate) last_seen: i64,
}

/// Keep-alive status of an auto-connect (pinned) contact; `connected` = a live iroh connection.
#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct PinLink {
    pub(crate) connected: bool,
    pub(crate) last_ok: i64,
    pub(crate) path: String,
}

/// One `topic_members` entry; `tepercaya` decides whether this peer may be used as a basis for DIALING others (sentinel nudge gate), not just as a push target.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TopicMember {
    pub(crate) last_seen: i64,
    pub(crate) tepercaya: bool,
}

#[derive(Clone)]
pub struct Node {
    pub(crate) endpoint: Endpoint,
    pub(crate) gossip: Gossip,
    pub(crate) self_id: String,
    pub(crate) config_path: PathBuf,

    /// Signal "config.json was just written" (e.g. Laravel `writeDaemonConfig()` plus `POST /config/nickname/refresh`); lets `spawn_directory_bootstrap` build as soon as `presence_url` appears.
    pub(crate) config_ready: Arc<tokio::sync::Notify>,

    /// Event bus → all `/events` SSE connections.
    pub(crate) events: broadcast::Sender<String>,
    /// How many events were ever dropped because an `/events` subscriber lagged; monotonic per process.
    pub(crate) events_dropped: Arc<AtomicU64>,

    /// topic hex → (gossip broadcast sender, mode, generation); `generation` bumps per NEW subscribe so a dying old reader cannot remove its replacement's entry.
    pub(crate) topics: Arc<Mutex<HashMap<String, (GossipSender, TopicMode, u64)>>>,
    /// Subscribe generation counter (monotonic per process).
    pub(crate) topic_gen: Arc<AtomicU64>,
    /// topic hex → (abort handle of the `topic_reader` task, subscription generation). Separate from `topics` because dropping that entry alone leaves the reader holding the `GossipReceiver`; generation-guarded like `reader_cleanup`.
    pub(crate) topic_readers: Arc<Mutex<HashMap<String, (tokio::task::AbortHandle, u64)>>>,
    /// Topics forgotten locally: the anti-resurrection gate for `merge_and_emit`; lives for the process only.
    pub(crate) forgotten: Arc<Mutex<std::collections::HashSet<String>>>,
    /// Concurrent catch-up dial quota across the process, so a boot does not fan out hundreds of simultaneous dials.
    pub(crate) catch_up_slots: Arc<Semaphore>,
    /// Separate quota for the nudge retry chain, taken before `catch_up_slots`, so retries have their own ceiling.
    pub(crate) retry_slots: Arc<Semaphore>,

    /// `doc` pipe: opaque per-topic CRDT-LWW stores (lazy-load).
    pub(crate) docs: Arc<Mutex<HashMap<String, DocStore>>>,
    pub(crate) docs_dir: PathBuf,

    /// Contact directory (CRDT), synced to any peer via `contact-sync`.
    pub(crate) contacts: Arc<Mutex<ContactStore>>,

    /// Auto-connect contacts: LOCAL preference of this node, not CRDT (see pins.rs); always synced by `spawn_maintenance`.
    pub(crate) pins: Arc<Mutex<PinStore>>,

    /// Contact trust: LOCAL preference, not CRDT (see trust.rs), else any peer could gossip trusted claims.
    pub(crate) trust: Arc<Mutex<TrustStore>>,

    /// Local contact name override: LOCAL and PRIVATE, not CRDT (see local_names.rs).
    pub(crate) local_names: Arc<Mutex<crate::local_names::LocalNameStore>>,

    /// Per-contact liveness: LOCAL observation, not CRDT (see liveness.rs). LEAF LOCK: take last, hold no other lock.
    pub(crate) liveness: Arc<Mutex<crate::liveness::LivenessStore>>,
    /// Hiding thresholds, read once from env at boot (`Copy`, no Mutex).
    pub(crate) liveness_policy: crate::liveness::LivenessPolicy,

    /// Own X25519 keypair (mailbox ECDH) and pubkey hex.
    pub(crate) enc_secret: Arc<StaticSecret>,
    pub(crate) self_enc_pubkey: String,

    /// Path of `ca.key` (its presence = this machine is the "founder") plus the membership cert.
    pub(crate) ca_key_path: PathBuf,
    pub(crate) membership_cert_path: PathBuf,

    /// Incoming files directory (blob transfer).
    pub(crate) incoming_dir: PathBuf,
    /// Bookkeeping over the directory above: origin, landing and last-touch times, quota/TTL/LRU; coexists with `incoming_dir`.
    pub(crate) blobs: Arc<crate::blob_store::BlobStore>,
    /// Blobs the app layer marked "do not sweep"; domain-neutral, the kernel knows only the id.
    pub(crate) blob_pins: crate::blob_store::BlobPinSet,
    /// `GET /blobs/{id}` touches not yet folded into the sidecar; kept in memory and folded once per housekeeping tick.
    pub(crate) blob_atime: crate::blob_store::AtimeMap,

    /// Custody pipe: encrypted BYTE deposits with ≤3 other contacts (custody.rs).
    pub(crate) custody: Arc<crate::custody::CustodyStore>,
    /// `blob_id`s currently being received via custody; the reservation stops concurrent duplicate transfers. `std::sync::Mutex`, never held across `await`.
    pub(crate) blob_inflight: Arc<std::sync::Mutex<HashSet<String>>>,
    /// `custody_id`s being sent/written; sweep and evict must skip them.
    pub(crate) custody_inflight: Arc<std::sync::Mutex<HashSet<String>>>,
    /// Bytes PROMISED but not yet committed; without this parallel connections could bypass the custody quota.
    pub(crate) custody_reservations: Arc<std::sync::Mutex<crate::custody::CustodyReservations>>,
    /// `recipient → (next_attempt_ms, attempts)`: brake on dial storms to dead recipients; not persisted. Not liveness-based, since `retain_known` prunes non-contacts.
    pub(crate) custody_backoff: Arc<Mutex<HashMap<String, (i64, u32)>>>,

    /// Mailbox pipe: store-and-forward deposits with (app,id) dedupe.
    pub(crate) mailbox_outbox: Arc<MailboxOutboxStore>,
    pub(crate) mailbox_seen: Arc<Mutex<SeenSet>>,
    /// DURABLE receiver-side landing; SSE `/events` has no memory. Drained via `GET /mailbox/inbox` + `POST /mailbox/ack`.
    pub(crate) mailbox_inbox: Arc<MailboxInboxStore>,
    /// Dynamic router determining if an incoming mailbox kind is owned by Rust core.
    pub(crate) mailbox_router: Arc<std::sync::RwLock<Option<crate::cli::MailboxRouterFn>>>,
    /// Dynamic listener delivering Rust-owned incoming mailbox messages to the in-process event bus.
    pub(crate) mailbox_listener: Arc<std::sync::RwLock<Option<crate::cli::MailboxListenerFn>>>,

    /// Feed pipe: append-only content-addressed fork-aware store.
    pub(crate) feed_store: Arc<FeedStore>,

    /// Peers found via mDNS on the same LAN; pure "nearby" UX.
    pub(crate) lan_neighbors: Arc<Mutex<HashMap<String, NeighborInfo>>>,
    /// topic hex → endpoint_ids currently gossip neighbors IN THAT TOPIC; per-topic so a dead reader can remove its own presence exactly. Read "who is online" through `online_peer_ids()` (union).
    pub(crate) online_peers: Arc<Mutex<HashMap<String, HashSet<String>>>>,
    /// topic hex → peers known to care about the topic, as `peer → TopicMember`. Sources: the caller's `members` argument, inbound merge-sync/feed-sync ALPN `remote_id()`, and writers whose sentinel nudge we pull. Separate from `online_peers`, which gossip traffic fills; newest first, capped at `TOPIC_MEMBERS_CAP`.
    pub(crate) topic_members: Arc<Mutex<HashMap<String, HashMap<String, TopicMember>>>>,
    /// Gossip nudge bookkeeping (generation dedupe, pull debounce, broadcast brake); see `sentinel.rs`.
    pub(crate) sentinel: Arc<Mutex<crate::sentinel::SentinelState>>,
    /// endpoint_id → when the peer was LAST proven alive (`NeighborUp` or a gossip message); lets `reap_ghost_presence` avoid judging from stale snapshots.
    pub(crate) presence_seen: Arc<Mutex<HashMap<String, i64>>>,

    /// Keep-alive status per auto-connect (pinned) contact, endpoint_id → PinLink; filled by `spawn_pin_keepalive`, read by `GET /pins/status`.
    pub(crate) pinned_links: Arc<Mutex<HashMap<String, crate::state::PinLink>>>,

    /// QR trust-binding nonces (nonce hex → expiry_ms); in-memory only, see trust.rs.
    pub(crate) qr_nonces: Arc<Mutex<HashMap<String, i64>>>,

    /// Per-topic doc symmetric keys (topic hex → list of 32-byte keys, NEWEST FIRST), set by `POST /docs/key`; doc values are ChaCha20-encrypted before save+broadcast. In-memory. A list because group key rotation leaves old messages encrypted with old keys.
    pub(crate) topic_keys: Arc<Mutex<HashMap<String, Vec<[u8; 32]>>>>,

    /// `stream` pipe: fenced byte tunnels (`streams.json`); config is loaded ONCE at boot.
    pub(crate) streams: Arc<crate::stream::StreamState>,
}

impl TopicMode {
    /// Stable label for `GET /topics`, used by humans and test scripts; do not change.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            TopicMode::Ephemeral => "ephemeral",
            TopicMode::MergeDoc => "merge_doc",
            TopicMode::AppendFeed => "append_feed",
        }
    }
}

/// Keys kept per topic. A dropped key is one that opens old messages, so the limit is loose (64 rotations) and MUST be ≥ the frontend key-history limit (`lib/groups.js::setKeys`).
const MAX_TOPIC_KEYS: usize = 64;

/// Inserts `key` as newest, dedupes, trims the oldest; separate from `Node` so it is testable without an iroh endpoint.
fn push_topic_key(keys: &mut Vec<[u8; 32]>, key: [u8; 32]) {
    keys.retain(|k| k != &key);
    keys.insert(0, key);
    keys.truncate(MAX_TOPIC_KEYS);
}

impl Node {
    /// Keys of this topic, newest first; empty = unencrypted.
    pub(crate) async fn keys_for_topic(&self, topic: &str) -> Vec<[u8; 32]> {
        self.topic_keys
            .lock()
            .await
            .get(topic)
            .cloned()
            .unwrap_or_default()
    }

    /// Records a key as the NEWEST for this topic; idempotent (a known key moves to the front), since the frontend re-registers the whole history on each open.
    pub(crate) async fn remember_topic_key(&self, topic: &str, key: [u8; 32]) {
        let mut map = self.topic_keys.lock().await;
        push_topic_key(map.entry(topic.to_string()).or_default(), key);
    }

    /// Union of endpoint_ids online in ANY topic; `BTreeSet` for stable `/presence/online` output.
    pub(crate) async fn online_peer_ids(&self) -> Vec<String> {
        self.online_peers
            .lock()
            .await
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// `true` if `peer` is still online via a topic other than `except_topic`; lets reader cleanup send SSE `offline` only when the peer left the union.
    pub(crate) async fn peer_online_elsewhere(&self, except_topic: &str, peer: &str) -> bool {
        self.online_peers
            .lock()
            .await
            .iter()
            .any(|(t, peers)| t != except_topic && peers.contains(peer))
    }

    /// Checks if a mailbox message is routed to Rust rather than legacy backend.
    pub(crate) fn is_rust_owned(&self, app: &str, msg_type: &str) -> bool {
        if let Ok(guard) = self.mailbox_router.read() {
            if let Some(router) = &*guard {
                return router(app, msg_type);
            }
        }
        false
    }
}

#[cfg(test)]
mod topic_key_tests {
    use super::{push_topic_key, MAX_TOPIC_KEYS};

    fn k(n: u8) -> [u8; 32] {
        [n; 32]
    }

    #[test]
    fn newest_key_first_and_not_duplicated() {
        let mut keys = Vec::new();
        push_topic_key(&mut keys, k(1));
        push_topic_key(&mut keys, k(2));
        push_topic_key(&mut keys, k(1)); // frontend mendaftar ulang riwayat tiap buka percakapan
        assert_eq!(keys, vec![k(1), k(2)], "dedup + move to front, no growth");
    }

    // Trimming must drop the OLDEST: the frontend registers history oldest → newest.
    #[test]
    fn over_limit_drops_oldest() {
        let mut keys = Vec::new();
        for n in 0..(MAX_TOPIC_KEYS as u8 + 5) {
            push_topic_key(&mut keys, k(n));
        }
        assert_eq!(keys.len(), MAX_TOPIC_KEYS);
        assert_eq!(keys[0], k(MAX_TOPIC_KEYS as u8 + 4), "terbaru tetap di depan");
        assert_eq!(keys[MAX_TOPIC_KEYS - 1], k(5), "the five oldest keys dropped");
    }
}
