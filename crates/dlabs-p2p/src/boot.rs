//! Two-phase daemon bootstrap: `prepare_local()` (identity + config, before network), then
//! `join_network()` (bind iroh endpoint + mDNS → `Node`); the HTTP router and ALPNs are assembled in `run()`.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{extract::DefaultBodyLimit, routing::get, routing::post, Router as AxumRouter};
use iroh::{endpoint_info::UserData, protocol::Router, Endpoint, SecretKey};
use iroh_gossip::net::{Gossip, GOSSIP_ALPN};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use rand_core::{OsRng, RngCore};
use tokio::sync::{broadcast, Mutex};
use tracing::{info, warn};

use crate::cli::{Args, P2pConfig};
use crate::diagnostics::{
    connect, get_config, gossip_stats, identity, lan_list_neighbors, presence_online,
    presence_search, refresh_nickname, relay_status, set_config,
    PingPong, PING_ALPN,
};
use crate::blob::{
    blob_status, get_blob, list_blob_pins, pull_blob, send_blob, set_blob_pin, BlobProto,
    BlobPullProto, BLOB_ALPN, BLOB_PULL_ALPN, MAX_BLOB,
};
use crate::ca::{
    ca_import_cert, ca_issue, ca_status, ca_trust_add, ca_trust_list, ca_trust_remove,
};
use crate::contacts::{
    list_contacts, remove_contact, search_contacts, set_local_name, upsert_contact, ContactStore,
    ContactSyncProto, CONTACT_SYNC_ALPN,
};
use crate::crypto::{self, load_or_create_enc_key};
use crate::custody::{
    custody_status, CustodyDeliverProto, CustodyStore, CustodyStoreProto, CUSTODY_DELIVER_ALPN,
    CUSTODY_STORE_ALPN,
};
use crate::doc::{
    doc_delete, doc_forget, doc_list_entries, doc_put, doc_put_many, join_doc, list_docs,
    set_doc_key,
};
use crate::fabric::{events_sse, topics_list, topics_publish, topics_subscribe};
use crate::feed::{
    feed_append, feed_get, feed_heads, feed_inventory, feed_status, feed_subscribe, FeedSyncProto,
    FEED_SYNC_ALPN,
};
use crate::mailbox::{
    mailbox_inbox_ack, mailbox_inbox_list, mailbox_outbox_status, mailbox_send, MailboxProto,
    MailboxRelayProto, MAILBOX_ALPN,
    MAILBOX_RELAY_ALPN,
};
use crate::merge_sync::{MergeSyncProto, MERGE_SYNC_ALPN};
use crate::pins::{list_pins, pins_status, set_pin, PinStore};
use crate::settings::Settings;
use crate::signal::{send_signal, SignalProto, SIGNAL_ALPN};
use crate::state::{NeighborInfo, Node};
use crate::stream::{spawn_forwarders, streams_status, StreamProto, StreamState, STREAM_ALPN};
use crate::trust::{issue_qr_nonce, TrustQrProto, TrustStore, TRUST_QR_ALPN};
use crate::util::{cors_layer, ensure_dir, load_or_create_identity, now_ms, to_hex};
use x25519_dalek::StaticSecret;

#[allow(dead_code)]
pub(crate) fn main() -> Result<()> {
    P2pNode::run_cli()
}

struct PreparedLocal {
    secret_key: SecretKey,
    self_id: String,
    settings: Settings,
    runtime_dir: PathBuf,
    contacts: ContactStore,
    pins: PinStore,
    trust: TrustStore,
    local_names: crate::local_names::LocalNameStore,
    liveness: crate::liveness::LivenessStore,
    liveness_policy: crate::liveness::LivenessPolicy,
    enc_secret: StaticSecret,
    self_enc_pubkey: String,
    ca_key_path: PathBuf,
    membership_cert_path: PathBuf,
    incoming_dir: PathBuf,
    streams: Arc<StreamState>,
}

async fn prepare_local(args: &Args) -> Result<PreparedLocal> {
    let secret_key = load_or_create_identity(&args.identity)?;
    let self_id = secret_key.public().to_string();
    info!(endpoint_id = %self_id, "identitas p2pd siap");

    let settings = Settings::load(&args.config);
    let runtime_dir = ensure_dir(&args.runtime_dir());
    let incoming_dir = ensure_dir(&runtime_dir.join("incoming"));

    let mut contacts = ContactStore::load_or_create(&runtime_dir.join("contacts.automerge"))
        .context("init contacts CRDT store")?;
    let pins = PinStore::load_or_create(&runtime_dir.join("pinned_contacts.json"));
    let trust = TrustStore::load_or_create(&runtime_dir.join("trusted_contacts.json"));
    let local_names =
        crate::local_names::LocalNameStore::load_or_create(&runtime_dir.join("local_names.json"));
    let liveness =
        crate::liveness::LivenessStore::load_or_create(&runtime_dir.join("liveness.json"));
    // Logged so "fix not running" can be told apart from "old binary still running".
    let liveness_policy = crate::liveness::LivenessPolicy::from_env();
    info!(
        ttl_ms = liveness_policy.ttl_ms,
        grace_ms = liveness_policy.grace_ms,
        fail_streak_min = liveness_policy.fail_streak_min,
        hide = liveness_policy.hide_enabled,
        "liveness policy aktif"
    );
    // Same reason as above; the blob directory is where a stale binary costs the most.
    info!(
        cap = crate::blob_store::max_incoming_total_bytes(),
        local_cap = crate::blob_store::MAX_LOCAL_INCOMING_BYTES,
        ttl_secs = crate::blob_store::blob_ttl_secs(),
        grace_ms = crate::blob_store::blob_grace_ms(),
        adopt_grace_ms = crate::blob_store::blob_adopt_grace_ms(),
        tick_secs = crate::blob_store::blob_tick_secs(),
        "blob quota policy aktif"
    );

    let enc_secret =
        load_or_create_enc_key(&runtime_dir.join("enc.key")).context("init X25519 enc key")?;
    let self_enc_pubkey = crypto::public_hex(&enc_secret);

    // Own nickname is born here, before the HTTP router serves: `config.presence_name` wins, else seed a random 6-digit default ONCE (persisted in ContactStore).
    if let Some(name) = settings.presence_name.as_deref().filter(|s| !s.is_empty()) {
        let _ = contacts
            .upsert_nickname(&self_id, name, now_ms())
            .and_then(|_| contacts.save());
    } else if contacts.nickname_of(&self_id).is_none() {
        let default_name = (OsRng.next_u32() % 900_000 + 100_000).to_string();
        info!(nickname = %default_name, "nickname default disemai (lahir di daemon)");
        let _ = contacts
            .upsert_nickname(&self_id, &default_name, now_ms())
            .and_then(|_| contacts.save());
    }
    // Own enc_pubkey must be stored and signed; fail loudly, otherwise E2E mailbox to this node dies silently.
    let enc_pubkey_sig = to_hex(&secret_key.sign(self_enc_pubkey.as_bytes()).to_bytes());
    contacts
        .upsert_self_enc_pubkey(&self_id, &self_enc_pubkey, &enc_pubkey_sig, now_ms())
        .and_then(|_| contacts.save())
        .context("assert own enc_pubkey to directory")?;

    // Tunnel config is deliberately not `config.json`: Laravel rewrites that file with a fixed key list. See the `stream` module.
    let streams = Arc::new(StreamState::load(&runtime_dir.join("streams.json")));

    Ok(PreparedLocal {
        secret_key,
        self_id,
        settings,
        runtime_dir: runtime_dir.clone(),
        contacts,
        pins,
        trust,
        local_names,
        liveness,
        liveness_policy,
        enc_secret,
        self_enc_pubkey,
        ca_key_path: runtime_dir.join("ca.key"),
        membership_cert_path: runtime_dir.join("membership.cert"),
        incoming_dir,
        streams,
    })
}

async fn join_network(args: &Args, local: PreparedLocal) -> Result<(Node, Option<MdnsAddressLookup>)> {
    // N0 preset = pkarr/DNS discovery + default n0 relay (dial-by-key through NAT).
    let mut builder = Endpoint::builder(iroh::endpoint::presets::N0).secret_key(local.secret_key);

    if local.settings.relay_disabled() {
        builder = builder.relay_mode(iroh::RelayMode::Disabled);
        info!("relay dinonaktifkan (direct-only mode)");
    } else if let Some(url) = local.settings.relay_url.as_deref().filter(|s| !s.is_empty()) {
        match url.parse::<iroh::RelayUrl>() {
            Ok(ru) => {
                builder = builder.relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::from(ru)));
                info!(relay = url, "pakai relay custom (self-host)");
            }
            Err(e) => warn!(relay = url, error = %e, "relay_url invalid, fallback relay default"),
        }
    }
    if !local.settings.direct_addrs.is_empty() {
        let lookup = iroh::address_lookup::MemoryLookup::new();
        for (id_str, addrs) in &local.settings.direct_addrs {
            if let Ok(eid) = id_str.parse::<iroh::EndpointId>() {
                let parsed: Vec<SocketAddr> = addrs.iter().filter_map(|s| s.parse().ok()).collect();
                if !parsed.is_empty() {
                    lookup.add_endpoint_info(iroh::EndpointAddr::from_parts(
                        eid,
                        parsed.into_iter().map(iroh::TransportAddr::Ip),
                    ));
                }
            }
        }
        builder = builder.address_lookup(lookup);
    }
    if args.p2p_port != 0 {
        builder = builder
            .bind_addr(SocketAddr::from(([0, 0, 0, 0], args.p2p_port)))
            .context("bind_addr p2p-port")?;
    }

    let endpoint = builder.bind().await.context("bind iroh endpoint")?;

    let lan_neighbors: Arc<Mutex<HashMap<String, NeighborInfo>>> =
        Arc::new(Mutex::new(HashMap::new()));
    // mDNS registration needs `endpoint.id()` (pre-Node) while its stream consumer needs `Node`, so setup is here and the consumer in `run()`.
    let mdns = setup_mdns(&endpoint, &local.settings);

    let (events_tx, _) = broadcast::channel::<String>(512);
    let gossip = Gossip::builder().spawn(endpoint.clone());

    let docs_dir = ensure_dir(&local.runtime_dir.join("docs"));
    let mailbox_outbox = Arc::new(
        crate::mailbox::MailboxOutboxStore::new(local.runtime_dir.join("mailbox"))
            .context("init mailbox outbox")?,
    );
    let mailbox_seen = Arc::new(Mutex::new(crate::mailbox::SeenSet::load_or_create(
        local.runtime_dir.join("mailbox_seen.json"),
    )));
    let mailbox_inbox = Arc::new(
        crate::mailbox::MailboxInboxStore::new(local.runtime_dir.join("mailbox_inbox"))
            .context("init mailbox inbox")?,
    );
    let feed_store = Arc::new(
        crate::feed::FeedStore::new(local.runtime_dir.join("feed")).context("init feed store")?,
    );
    let custody = Arc::new(
        CustodyStore::new(local.runtime_dir.join("custody")).context("init custody store")?,
    );
    let blobs = Arc::new(
        crate::blob_store::BlobStore::new(local.incoming_dir.clone())
            .context("init blob store")?,
    );
    let blob_pins = Arc::new(std::sync::Mutex::new(
        crate::blob_store::BlobPinStore::load_or_create(local.runtime_dir.join("blob_pins.json")),
    ));

    let node = Node {
        endpoint,
        gossip,
        self_id: local.self_id,
        config_path: args.config.clone(),
        config_ready: Arc::new(tokio::sync::Notify::new()),
        events: events_tx,
        events_dropped: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        topics: Arc::new(Mutex::new(HashMap::new())),
        topic_gen: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        topic_readers: Arc::new(Mutex::new(HashMap::new())),
        forgotten: Arc::new(Mutex::new(std::collections::HashSet::new())),
        catch_up_slots: Arc::new(tokio::sync::Semaphore::new(crate::fabric::CATCH_UP_CONCURRENCY)),
        retry_slots: Arc::new(tokio::sync::Semaphore::new(crate::fabric::RETRY_CONCURRENCY)),
        docs: Arc::new(Mutex::new(HashMap::new())),
        docs_dir,
        contacts: Arc::new(Mutex::new(local.contacts)),
        pins: Arc::new(Mutex::new(local.pins)),
        trust: Arc::new(Mutex::new(local.trust)),
        local_names: Arc::new(Mutex::new(local.local_names)),
        liveness: Arc::new(Mutex::new(local.liveness)),
        liveness_policy: local.liveness_policy,
        enc_secret: Arc::new(local.enc_secret),
        self_enc_pubkey: local.self_enc_pubkey,
        ca_key_path: local.ca_key_path,
        membership_cert_path: local.membership_cert_path,
        incoming_dir: local.incoming_dir,
        blobs,
        blob_pins,
        blob_atime: Arc::new(std::sync::Mutex::new(HashMap::new())),
        mailbox_outbox,
        mailbox_seen,
        mailbox_inbox,
        mailbox_router: Arc::new(std::sync::RwLock::new(args.mailbox_router.clone())),
        mailbox_listener: Arc::new(std::sync::RwLock::new(args.mailbox_listener.clone())),
        feed_store,
        custody,
        blob_inflight: Arc::new(std::sync::Mutex::new(HashSet::new())),
        custody_inflight: Arc::new(std::sync::Mutex::new(HashSet::new())),
        custody_reservations: Arc::new(std::sync::Mutex::new(Default::default())),
        custody_backoff: Arc::new(Mutex::new(HashMap::new())),
        lan_neighbors,
        online_peers: Arc::new(Mutex::new(HashMap::new())),
        topic_members: Arc::new(Mutex::new(HashMap::new())),
        sentinel: Arc::new(Mutex::new(Default::default())),
        presence_seen: Arc::new(Mutex::new(HashMap::new())),
        pinned_links: Arc::new(Mutex::new(HashMap::new())),
        qr_nonces: Arc::new(Mutex::new(HashMap::new())),
        topic_keys: Arc::new(Mutex::new(HashMap::new())),
        streams: local.streams,
    };
    Ok((node, mdns))
}

/// Sets up LAN neighbor discovery (mDNS): registration only; the `DiscoveryEvent` consumer is `spawn_mdns_bridge` in `run()`. The caller must keep the handle alive; `None` = setup failed, continue without LAN discovery.
fn setup_mdns(endpoint: &Endpoint, settings: &Settings) -> Option<MdnsAddressLookup> {
    let mdns = match MdnsAddressLookup::builder().build(endpoint.id()) {
        Ok(m) => m,
        Err(e) => {
            warn!(error = %e, "failed to set up mdns LAN discovery, continuing without it");
            return None;
        }
    };
    if let Err(e) = endpoint.address_lookup().map(|s| s.add(mdns.clone())) {
        warn!(error = %e, "failed to register mdns with the endpoint address_lookup");
    }
    if let Some(name) = settings.presence_name.as_deref().filter(|s| !s.is_empty()) {
        match UserData::try_from(name.to_string()) {
            Ok(ud) => endpoint.set_user_data_for_address_lookup(Some(ud)),
            Err(e) => warn!(error = %e, "presence_name invalid as mdns UserData"),
        }
    }
    Some(mdns)
}

/// Running P2P node and server handle.
#[derive(Clone)]
pub struct P2pHandle {
    pub(crate) node: Node,
    pub(crate) local_addr: SocketAddr,
    pub(crate) shutdown_tx: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    pub(crate) server_task: Arc<tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
    // Dropping the iroh Router aborts its accept loop, so the handle owns it for the node's lifetime.
    router: Router,
}

impl std::fmt::Debug for P2pHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("P2pHandle")
            .field("endpoint_id", &self.node.self_id)
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

impl P2pHandle {
    pub fn node(&self) -> &Node {
        &self.node
    }

    pub fn endpoint_id(&self) -> &str {
        &self.node.self_id
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.node.events.subscribe()
    }

    pub async fn shutdown(&self) {
        if let Ok(mut lock) = self.shutdown_tx.lock() {
            if let Some(tx) = lock.take() {
                let _ = tx.send(());
            }
        }
        let task = {
            let mut lock = self.server_task.lock().await;
            lock.take()
        };
        if let Some(handle) = task {
            let _ = handle.await;
        }
        if let Err(error) = self.router.shutdown().await {
            tracing::warn!(%error, "p2p router shutdown failed");
        }
    }

    // --- Mailbox API ---
    pub async fn mailbox_send(
        &self,
        recipient: &str,
        app: &str,
        msg_type: &str,
        id: &str,
        payload: &str,
    ) -> Result<bool> {
        if crate::util::decode_hex32(recipient).is_none() {
            anyhow::bail!("recipient is not a valid endpoint_id");
        }
        if app.is_empty() || id.is_empty() {
            anyhow::bail!("app and id are required");
        }
        let entry = crate::mailbox::prepare_message(&self.node, recipient, app, msg_type, id, payload)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let n = self.node.clone();
        let (a, i) = (app.to_string(), id.to_string());
        tokio::spawn(async move { crate::mailbox::deliver_mailbox(&n, entry, &a, &i).await });
        Ok(true)
    }

    pub fn mailbox_inbox_list(&self, app: &str, limit: usize) -> Vec<serde_json::Value> {
        self.node
            .mailbox_inbox
            .list(Some(app), limit)
            .into_iter()
            .map(|e| serde_json::to_value(e).unwrap_or(serde_json::Value::Null))
            .collect()
    }

    pub fn mailbox_inbox_ack(&self, app: &str, id: &str) -> bool {
        self.node.mailbox_inbox.remove(app, id)
    }

    pub fn mailbox_outbox_count(&self) -> usize {
        self.node.mailbox_outbox.all().len()
    }

    // --- Doc API ---
    pub async fn doc_join(&self, topic: &str, bootstrap_peers: &[String]) -> Result<()> {
        crate::doc::join_doc_internal(&self.node, topic, bootstrap_peers).await
    }

    pub async fn doc_put(&self, topic: &str, key: &str, value: &str) -> Result<()> {
        crate::doc::doc_put_internal(&self.node, topic, key, value).await
    }

    pub async fn doc_put_many(&self, topic: &str, entries: Vec<(String, String)>) -> Result<()> {
        crate::doc::doc_put_many_internal(&self.node, topic, entries).await
    }

    pub async fn doc_delete(&self, topic: &str, key: &str) -> Result<()> {
        crate::doc::doc_delete_internal(&self.node, topic, key).await
    }

    pub async fn doc_get_entries(&self, topic: &str) -> Result<HashMap<String, String>> {
        crate::doc::doc_get_entries_internal(&self.node, topic).await
    }

    /// Same contract as `POST /docs/key`: the 1:1 ECDH key with `peer`, or a group `key_hex`.
    pub async fn doc_set_key(&self, topic: &str, peer: Option<&str>, key_hex: Option<&str>) -> Result<()> {
        if crate::util::parse_topic(topic).is_none() {
            anyhow::bail!("topic is not 32-byte hex");
        }
        let key = if let Some(kh) = key_hex.filter(|s| !s.is_empty()) {
            crate::util::decode_hex32(kh).ok_or_else(|| anyhow::anyhow!("key_hex is not 32-byte hex"))?
        } else if let Some(peer) = peer.filter(|s| !s.is_empty()) {
            let peer_pub = self
                .node
                .contacts
                .lock()
                .await
                .enc_pubkey_of(peer)
                .ok_or_else(|| anyhow::anyhow!("peer unknown / enc_pubkey not verified"))?;
            crate::crypto::derive_shared_key(&self.node.enc_secret, &peer_pub)
                .ok_or_else(|| anyhow::anyhow!("failed to derive shared key"))?
        } else {
            anyhow::bail!("one of peer (1:1) or key_hex (group) is required");
        };
        self.node.remember_topic_key(topic, key).await;
        Ok(())
    }

    // --- Feed API ---
    pub async fn feed_subscribe(&self, feed_id: &str, members: &[String]) -> Result<()> {
        let bootstrap: Vec<iroh::EndpointId> = members.iter().filter_map(|m| m.parse().ok()).collect();
        self.node.feed_store.ensure_feed(feed_id);
        crate::fabric::ensure_subscribed(&self.node, feed_id, crate::state::TopicMode::AppendFeed, bootstrap)
            .await
            .map(|_| ())
    }

    pub fn feed_inventory(&self, feed_id: &str) -> Vec<serde_json::Value> {
        self.node
            .feed_store
            .inventory(feed_id)
            .into_iter()
            .filter_map(|e| serde_json::to_value(e).ok())
            .collect()
    }

    pub async fn feed_append(
        &self,
        app: &str,
        feed_id: &str,
        payload: &[u8],
        refs: &[String],
    ) -> Result<String> {
        crate::feed::feed_append_internal(&self.node, app, feed_id, payload, refs).await
    }

    pub fn feed_heads(&self, feed_id: &str) -> Vec<serde_json::Value> {
        self.node
            .feed_store
            .heads(feed_id)
            .into_iter()
            .map(|h| serde_json::json!({ "event_id": h.event_id, "seq": h.seq }))
            .collect()
    }

    pub fn feed_get(&self, feed_id: &str, event_id: &str) -> Option<serde_json::Value> {
        self.node
            .feed_store
            .get(feed_id, event_id)
            .map(|e| serde_json::to_value(e).unwrap_or(serde_json::Value::Null))
    }

    pub fn feed_get_frame(&self, feed_id: &str, event_id: &str) -> Option<serde_json::Value> {
        self.node.feed_store.get(feed_id, event_id).map(|e| {
            serde_json::json!({
                "type": "feed",
                "app": e.app,
                "feed_id": e.feed_id,
                "event_id": e.event_id,
                "refs": e.refs,
                "seq": e.seq,
                "sender": e.sender,
                "payload": crate::util::b64_encode(&e.payload),
            })
        })
    }

    pub async fn contact_ids(&self) -> Vec<String> {
        crate::contacts::list_contacts_internal(&self.node, false)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|c| c.get("endpoint_id").and_then(serde_json::Value::as_str).map(str::to_string))
            .collect()
    }

    // --- Blobs API ---
    pub async fn blob_send(&self, peer: &str, mime: &str, body: bytes::Bytes) -> Result<String> {
        crate::blob::blob_send_internal(&self.node, peer, mime, body).await
    }

    /// Stores bytes locally (no peer) under their sha256 and pins them, as `LocalBlob::put` does; returns the id.
    pub fn blob_put_local(&self, mime: &str, body: &[u8]) -> Result<String, String> {
        let id = crate::blob::blob_put_local_internal(&self.node, mime, body).map_err(|e| e.to_string())?;
        let _ = self.blob_pin(&id, true);
        Ok(id)
    }

    /// Endpoint ids with a live presence right now.
    pub async fn online_peer_ids(&self) -> Vec<String> {
        self.node.online_peer_ids().await
    }

    /// The mime a stored blob was saved with, when the sidecar exists.
    pub fn blob_mime(&self, id: &str) -> Option<String> {
        if !crate::blob::is_valid_blob_id(id) {
            return None;
        }
        let mime = std::fs::read_to_string(self.node.incoming_dir.join(format!("{id}.mime"))).ok()?;
        let mime = mime.trim().to_string();
        (!mime.is_empty()).then_some(mime)
    }

    pub async fn blob_get(&self, id: &str) -> Option<bytes::Bytes> {
        let path = self.node.incoming_dir.join(id);
        std::fs::read(path).ok().map(bytes::Bytes::from)
    }

    pub fn blob_has(&self, id: &str) -> bool {
        crate::blob::is_valid_blob_id(id) && self.node.incoming_dir.join(id).exists()
    }

    pub async fn blob_pull(&self, peer: &str, id: &str) -> Result<()> {
        crate::blob::blob_pull_internal(&self.node, peer, id).await
    }

    /// Same as `PUT /blobs/{id}/pin`: pinned ids are immune to sweeping; unpinning never deletes bytes.
    pub fn blob_pin(&self, id: &str, pinned: bool) -> Result<bool> {
        if !crate::blob::is_valid_blob_id(id) {
            anyhow::bail!("id is not valid sha256 hex");
        }
        Ok(crate::blob_store::lock_pins(&self.node.blob_pins).set(id, pinned))
    }

    /// Lists every currently pinned blob id on this node.
    #[must_use]
    pub fn blob_pins(&self) -> Vec<String> {
        crate::blob_store::lock_pins(&self.node.blob_pins).list()
    }

    // --- Contacts API ---
    pub async fn contact_list(&self, include_stale: bool) -> Vec<serde_json::Value> {
        crate::contacts::list_contacts_internal(&self.node, include_stale)
            .await
            .unwrap_or_default()
    }

    /// Adds a contact; `trusted` is granted only on physical proof (mDNS neighbor or a QR nonce verified over P2P).
    pub async fn contact_add(&self, endpoint_id: &str, trusted: bool, qr_nonce: Option<&str>) -> Result<()> {
        crate::contacts::contact_upsert_verified_internal(&self.node, endpoint_id, trusted, qr_nonce).await
    }

    /// Unchecked upsert: only for callers that already proved the peer out of band (PIN pairing approved by the owner).
    pub async fn contact_upsert(&self, endpoint_id: &str, trusted: bool) -> Result<()> {
        crate::contacts::contact_upsert_internal(&self.node, endpoint_id, trusted).await
    }

    pub async fn contact_remove(&self, endpoint_id: &str) -> Result<()> {
        {
            let mut store = self.node.contacts.lock().await;
            store.remove(endpoint_id)?;
            store.save()?;
        }
        self.node.trust.lock().await.set(endpoint_id, false)?;
        self.node.local_names.lock().await.set(endpoint_id, None)?;
        let mut liveness = self.node.liveness.lock().await;
        liveness.forget(endpoint_id);
        liveness.flush()?;
        Ok(())
    }

    /// Visible contacts matching `query`, at most `limit` (clamped to 1..=100).
    pub async fn contact_search(&self, query: &str, limit: usize) -> Result<Vec<serde_json::Value>> {
        crate::contacts::search_contacts_internal(&self.node, query, limit, false).await
    }

    pub async fn contact_set_local_name(&self, endpoint_id: &str, local_name: Option<&str>) -> Result<()> {
        self.node.local_names.lock().await.set(endpoint_id, local_name)
    }

    // --- Pins API ---
    pub async fn pins_list(&self) -> Vec<String> {
        self.node.pins.lock().await.list()
    }

    pub async fn pin_set(&self, endpoint_id: &str, pinned: bool) -> Result<()> {
        self.node.pins.lock().await.set(endpoint_id, pinned)
    }

    // --- Trust API ---
    /// Short-lived QR trust-binding nonce: `{nonce, expires_at}` (ms).
    pub async fn issue_trust_qr_nonce(&self) -> serde_json::Value {
        let (nonce, expires_at) = crate::trust::issue_qr_nonce_internal(&self.node).await;
        serde_json::json!({ "nonce": nonce, "expires_at": expires_at })
    }

    // --- Config API ---
    pub fn settings(&self) -> Settings {
        Settings::load(&self.node.config_path)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        settings.save(&self.node.config_path)
    }

    pub async fn self_nickname(&self) -> Option<String> {
        self.node.contacts.lock().await.nickname_of(&self.node.self_id)
    }

    /// Applies `presence_name` from config.json to the own nickname and pushes it to connected peers.
    pub async fn refresh_nickname(&self) -> Result<bool> {
        crate::diagnostics::refresh_nickname_internal(&self.node).await
    }

    // --- CA API ---
    pub fn ca_status(&self) -> serde_json::Value {
        crate::ca::ca_status_internal(&self.node)
    }

    /// Issues a membership cert for `member_endpoint_id`; returns the cert JSON.
    pub fn ca_issue(&self, member_endpoint_id: &str) -> Result<serde_json::Value> {
        let cert = crate::ca::ca_issue_internal(&self.node, member_endpoint_id)?;
        Ok(serde_json::to_value(cert)?)
    }

    pub fn ca_import_cert(&self, cert: serde_json::Value) -> Result<()> {
        let cert: crate::ca::MembershipCert =
            serde_json::from_value(cert).context("invalid membership cert")?;
        crate::ca::ca_import_cert_internal(&self.node, &cert)
    }

    pub fn ca_trust_list(&self) -> Vec<String> {
        crate::ca::ca_trust_list_internal(&self.node)
    }

    pub fn ca_trust_add(&self, ca_pubkey: &str) -> Result<()> {
        crate::ca::ca_trust_add_internal(&self.node, ca_pubkey)
    }

    pub fn ca_trust_remove(&self, ca_pubkey: &str) -> Result<()> {
        crate::ca::ca_trust_remove_internal(&self.node, ca_pubkey)
    }

    // --- LAN API ---
    pub async fn lan_neighbors(&self) -> Vec<serde_json::Value> {
        crate::diagnostics::lan_neighbors_internal(&self.node)
            .await
            .into_iter()
            .map(|n| serde_json::to_value(n).unwrap_or(serde_json::Value::Null))
            .collect()
    }

    // --- Mailbox maintenance API ---
    pub fn mailbox_disk_stats(&self) -> crate::mailbox::MailboxDiskStats {
        crate::mailbox::mailbox_disk_stats(&self.node)
    }

    pub fn mailbox_compact(&self, max_age_hours: u64, dry_run: bool) -> crate::mailbox::MailboxCompactReport {
        let max_age_ms = i64::try_from(max_age_hours.saturating_mul(3_600_000)).unwrap_or(i64::MAX);
        crate::mailbox::mailbox_compact_internal(&self.node, max_age_ms, dry_run)
    }

    // --- Signal API ---
    pub async fn signal_send(&self, peer: &str, data: serde_json::Value) -> Result<()> {
        crate::signal::signal_send_internal(&self.node, peer, data).await
    }

    // --- Mailbox Router / Listener API ---
    pub fn set_mailbox_router<F>(&self, router: F)
    where
        F: Fn(&str, &str) -> bool + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.node.mailbox_router.write() {
            *guard = Some(Arc::new(router));
        }
    }

    pub fn set_mailbox_listener<F>(&self, listener: F)
    where
        F: Fn(crate::mailbox::MailboxIncoming) + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.node.mailbox_listener.write() {
            *guard = Some(Arc::new(listener));
        }
    }

    pub fn is_rust_owned(&self, app: &str, msg_type: &str) -> bool {
        self.node.is_rust_owned(app, msg_type)
    }

    pub fn drain_rust_mailbox(&self) -> Vec<crate::mailbox::MailboxIncoming> {
        let items = self.node.mailbox_inbox.list(None, 1000);
        let mut rust_items = Vec::new();
        for item in items {
            if self.node.is_rust_owned(&item.app, &item.msg_type) {
                rust_items.push(crate::mailbox::MailboxIncoming {
                    app: item.app.clone(),
                    msg_type: item.msg_type.clone(),
                    id: item.id.clone(),
                    payload: item.payload.clone(),
                    sender: item.sender.clone(),
                });
                self.node.mailbox_inbox.remove(&item.app, &item.id);
            }
        }
        rust_items
    }
}

pub struct P2pNode;

impl P2pNode {
    /// Starts the P2P node and HTTP/SSE server in-process, returning a handle to control it.
    pub async fn start(config: P2pConfig) -> Result<P2pHandle> {
        let local = prepare_local(&config).await?;
        let (node, mdns) = join_network(&config, local).await?;

        // ALPN router first, then background tasks: they dial peers immediately, so our own `GOSSIP_ALPN` and others must already accept.
        let router = Router::builder(node.endpoint.clone())
            .accept(GOSSIP_ALPN, node.gossip.clone())
            .accept(PING_ALPN, PingPong)
            .accept(MERGE_SYNC_ALPN, MergeSyncProto { node: node.clone() })
            .accept(CONTACT_SYNC_ALPN, ContactSyncProto { node: node.clone() })
            .accept(TRUST_QR_ALPN, TrustQrProto { node: node.clone() })
            .accept(BLOB_ALPN, BlobProto { node: node.clone() })
            .accept(BLOB_PULL_ALPN, BlobPullProto { node: node.clone() })
            .accept(CUSTODY_STORE_ALPN, CustodyStoreProto { node: node.clone() })
            .accept(CUSTODY_DELIVER_ALPN, CustodyDeliverProto { node: node.clone() })
            .accept(SIGNAL_ALPN, SignalProto { node: node.clone() })
            .accept(MAILBOX_ALPN, MailboxProto { node: node.clone() })
            .accept(MAILBOX_RELAY_ALPN, MailboxRelayProto { node: node.clone() })
            .accept(FEED_SYNC_ALPN, FeedSyncProto { node: node.clone() })
            .accept(STREAM_ALPN, StreamProto { host: node.clone() })
            .spawn();

        spawn_forwarders(node.clone());
        crate::tasks::spawn_resubscribe_known_topics(node.clone());
        crate::tasks::spawn_gossip_health(node.clone());
        crate::tasks::spawn_relay_watchdog(node.clone());
        crate::tasks::spawn_presence_heartbeat(node.clone());
        crate::tasks::spawn_maintenance(node.clone());
        crate::tasks::spawn_pin_keepalive(node.clone());
        crate::custody::spawn_custody_delivery(node.clone());
        crate::blob_store::spawn_blob_housekeeping(node.clone());
        crate::tasks::spawn_directory_bootstrap(node.clone());
        crate::tasks::spawn_directory_discovery(node.clone());
        if let Some(mdns) = mdns {
            crate::tasks::spawn_mdns_bridge(node.clone(), mdns);
        }

        let app = AxumRouter::new()
            .route("/healthz", get(|| async { "ok" }))
            .route("/relay", get(relay_status))
            .route("/identity", get(identity))
            .route("/config", get(get_config).post(set_config))
            .route("/config/nickname/refresh", post(refresh_nickname))
            .route("/connect", post(connect))
            .route("/events", get(events_sse))
            .route("/topics", get(topics_list))
            .route("/gossip/stats", get(gossip_stats))
            .route("/topics/subscribe", post(topics_subscribe))
            .route("/topics/publish", post(topics_publish))
            .route("/docs", post(join_doc).get(list_docs))
            .route("/docs/put", post(doc_put))
            .route("/docs/put_many", post(doc_put_many))
            .route("/docs/key", post(set_doc_key))
            .route("/docs/delete", post(doc_delete))
            .route("/docs/forget", post(doc_forget))
            .route("/docs/entries", get(doc_list_entries))
            .route("/feed/subscribe", post(feed_subscribe))
            .route("/feed/append", post(feed_append))
            .route("/feed/inventory", get(feed_inventory))
            .route("/feed/get", get(feed_get))
            .route("/feed/heads", get(feed_heads))
            .route("/feed/status", get(feed_status))
            .route("/crdt/contacts", get(list_contacts).post(upsert_contact))
            .route("/crdt/contacts/search", get(search_contacts))
            .route("/crdt/contacts/{endpoint_id}", axum::routing::delete(remove_contact))
            .route("/crdt/contacts/{endpoint_id}/local-name", axum::routing::put(set_local_name))
            .route("/pins", get(list_pins))
            .route("/pins/status", get(pins_status))
            .route("/pins/{endpoint_id}", axum::routing::put(set_pin))
            .route("/trust/qr/issue", post(issue_qr_nonce))
            .route("/blobs", post(send_blob))
            // matchit prefers static segments over `{id}`, as `/blobs/pull` already does next to `/blobs/{id}`.
            .route("/blobs/status", get(blob_status))
            .route("/blobs/pins", get(list_blob_pins))
            .route("/blobs/{id}", get(get_blob))
            .route("/blobs/{id}/pin", axum::routing::put(set_blob_pin))
            .route("/blobs/pull", post(pull_blob))
            .route("/signal", post(send_signal))
            .route("/mailbox/send", post(mailbox_send))
            .route("/mailbox/status", get(mailbox_outbox_status))
            .route("/mailbox/inbox", get(mailbox_inbox_list))
            .route("/mailbox/ack", post(mailbox_inbox_ack))
            .route("/custody/status", get(custody_status))
            .route("/streams", get(streams_status))
            .route("/ca/status", get(ca_status))
            .route("/ca/issue", post(ca_issue))
            .route("/ca/import-cert", post(ca_import_cert))
            .route("/ca/trust", get(ca_trust_list).post(ca_trust_add))
            .route("/ca/trust/{ca_pubkey}", axum::routing::delete(ca_trust_remove))
            .route("/lan/neighbors", get(lan_list_neighbors))
            .route("/presence/search", get(presence_search))
            .route("/presence/online", get(presence_online))
            .layer(DefaultBodyLimit::max(MAX_BLOB))
            .layer(cors_layer(&config.allow_origin))
            .with_state(node.clone());

        let listener = tokio::net::TcpListener::bind(config.addr)
            .await
            .with_context(|| format!("listen {}", config.addr))?;
        let local_addr = listener.local_addr()?;
        info!(addr = %local_addr, "p2pd HTTP listening");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        Ok(P2pHandle {
            node,
            local_addr,
            shutdown_tx: Arc::new(std::sync::Mutex::new(Some(shutdown_tx))),
            server_task: Arc::new(Mutex::new(Some(server_task))),
            router,
        })
    }

    pub fn run_cli() -> Result<()> {
        tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
            )
            .init();
        let config = P2pConfig::parse_cli();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .context("build tokio runtime")?;
        rt.block_on(async move {
            let handle = Self::start(config).await?;
            let _ = tokio::signal::ctrl_c().await;
            info!("p2pd shutting down gracefully...");
            handle.shutdown().await;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn start_node(dir: &std::path::Path) -> P2pHandle {
        let config_path = dir.join("config.json");
        std::fs::write(&config_path, r#"{"relay_mode":"disabled"}"#).expect("write config");
        P2pNode::start(P2pConfig {
            addr: "127.0.0.1:0".parse().expect("addr"),
            identity: dir.join("identity.key"),
            allow_origin: "*".to_string(),
            p2p_port: 0,
            config: config_path,
            mailbox_router: None,
            mailbox_listener: None,
        })
        .await
        .expect("start node")
    }

    #[tokio::test]
    async fn test_node_accepts_inbound_connections_after_start_returns() {
        let (dir_a, dir_b) = (tempfile::tempdir().expect("tmp"), tempfile::tempdir().expect("tmp"));
        let (a, b) = (start_node(dir_a.path()).await, start_node(dir_b.path()).await);
        let port = a.node.endpoint.bound_sockets().first().expect("bound socket").port();
        let addr = iroh::EndpointAddr::new(a.node.endpoint.id()).with_ip_addr(SocketAddr::from(([127, 0, 0, 1], port)));

        let pong = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let conn = b.node.endpoint.connect(addr, PING_ALPN).await.expect("connect");
            let (mut send, mut recv) = conn.open_bi().await.expect("open stream");
            send.write_all(b"ping").await.expect("write");
            send.finish().expect("finish");
            recv.read_to_end(64).await.expect("read")
        })
        .await
        .expect("inbound connection must be accepted");
        assert_eq!(pong, b"pong");

        a.shutdown().await;
        b.shutdown().await;
    }
}
