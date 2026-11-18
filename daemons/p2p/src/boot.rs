//! Bootstrap daemon dua fase: `prepare_local()` (identitas + config, sebelum network)
//! lalu `join_network()` (bind endpoint iroh + mDNS → `Node`). Router HTTP & ALPN dirakit
//! di `run()`.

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

use crate::cli::Args;
use crate::diagnostics::{
    connect, get_config, gossip_stats, identity, lan_list_neighbors, presence_online,
    presence_search, refresh_nickname, set_config,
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

pub(crate) fn main() -> Result<()> {
    // `RUST_LOG` dihormati (default `info`), BUKAN `with_max_level(INFO)` — filter global itu
    // mengabaikan `RUST_LOG` sepenuhnya, jadi log membership `iroh_gossip` tak pernah bisa
    // dinyalakan saat menelusuri masalah keanggotaan swarm — mis. `RUST_LOG=info,iroh_gossip=debug`.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args = Args::parse();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("build tokio runtime")?;
    rt.block_on(run(args))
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
    // Di-log supaya "fix tak jalan" bisa dibedakan dari "binary lama masih jalan" — mis. saat
    // volume storage harness menutupi binary daemon dengan build lama.
    let liveness_policy = crate::liveness::LivenessPolicy::from_env();
    info!(
        ttl_ms = liveness_policy.ttl_ms,
        grace_ms = liveness_policy.grace_ms,
        fail_streak_min = liveness_policy.fail_streak_min,
        hide = liveness_policy.hide_enabled,
        "liveness policy aktif"
    );
    // Alasan yang sama persis dgn baris di atas: tanpa jejak kebijakan di log, "fix tak jalan"
    // tak bisa dibedakan dari "binary lama masih jalan" — dan direktori blob adalah tempat
    // jebakan itu paling mahal (volume harness menutupi binary daemon).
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

    // Nickname diri LAHIR di sini — satu titik dengan address, bukan lazy dari Laravel
    // (mis. digenerate `P2pService::presenceNickname()` saat FE buka DChat, yang telat &
    // membuka boot-race). Aturan: `config.presence_name` (override user) menang; kalau kosong &
    // ContactStore belum punya nickname-diri, semai default acak 6-digit SEKALI. Karena
    // ContactStore persisten (automerge), boot berikutnya pakai yang sama → stabil, tak
    // regenerate. Ini jalan SEBELUM router HTTP melayani, jadi `/events`/`/identity` yang
    // sudah menjawab dijamin nickname-nya ada (race-safe by construction).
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
    // enc_pubkey diri WAJIB tersimpan + tertandatangani — kalau gagal, mailbox E2E ke
    // node ini mati senyap (peer tak bisa derive/verify kunci). Fail-loud, bukan `let _`.
    let enc_pubkey_sig = to_hex(&secret_key.sign(self_enc_pubkey.as_bytes()).to_bytes());
    contacts
        .upsert_self_enc_pubkey(&self_id, &self_enc_pubkey, &enc_pubkey_sig, now_ms())
        .and_then(|_| contacts.save())
        .context("assert enc_pubkey diri ke directory")?;

    // Config terowongan sengaja BUKAN `config.json`: berkas itu ditulis ulang Laravel
    // dengan daftar kunci tetap, jadi field terowongan di sana lenyap tanpa jejak pada
    // penulisan berikutnya. Lihat catatan modul `stream`.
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
    // preset N0 = discovery pkarr/DNS + relay n0 default (dial-by-key lewat NAT).
    let mut builder = Endpoint::builder(iroh::endpoint::presets::N0).secret_key(local.secret_key);

    let relay_disabled = local
        .settings
        .relay_mode
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("disabled"))
        || local
            .settings
            .relay_url
            .as_deref()
            .is_some_and(|u| u.eq_ignore_ascii_case("disabled") || u.eq_ignore_ascii_case("none"));

    if relay_disabled {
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
    // Registrasi mDNS butuh `endpoint.id()` (pra-Node); consumer stream-nya butuh `Node`
    // (utk jembatan mDNS→ContactStore), jadi dipisah: setup di sini, consumer di `run()`.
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

/// Setup LAN neighbor discovery (mDNS) — butuh `endpoint.id()`, jadi di fase network join.
/// HANYA registrasi (build + daftar ke `address_lookup` + set `UserData` nama); consumer
/// stream `DiscoveryEvent`-nya dispawn terpisah di `run()` sbg `spawn_mdns_bridge` karena
/// butuh `Node` (untuk menjembatani neighbor → ContactStore). Mengembalikan handle mdns —
/// pemanggil WAJIB menjaganya hidup (drop = discovery berhenti); di sini dipindahkan ke
/// task bridge yang memilikinya. `None` = mDNS gagal disiapkan, lanjut tanpa LAN discovery.
fn setup_mdns(endpoint: &Endpoint, settings: &Settings) -> Option<MdnsAddressLookup> {
    let mdns = match MdnsAddressLookup::builder().build(endpoint.id()) {
        Ok(m) => m,
        Err(e) => {
            warn!(error = %e, "gagal siapkan mdns LAN discovery, lanjut tanpa itu");
            return None;
        }
    };
    if let Err(e) = endpoint.address_lookup().map(|s| s.add(mdns.clone())) {
        warn!(error = %e, "gagal daftar mdns ke address_lookup endpoint");
    }
    if let Some(name) = settings.presence_name.as_deref().filter(|s| !s.is_empty()) {
        match UserData::try_from(name.to_string()) {
            Ok(ud) => endpoint.set_user_data_for_address_lookup(Some(ud)),
            Err(e) => warn!(error = %e, "presence_name tak valid sbg UserData mdns"),
        }
    }
    Some(mdns)
}

async fn run(args: Args) -> Result<()> {
    let local = prepare_local(&args).await?;
    let (node, mdns) = join_network(&args, local).await?;

    // ALPN dulu, BARU task latar. Urutan ini bukan kosmetik: `spawn_resubscribe_known_topics`
    // langsung men-dial peer untuk gossip/catch-up, dan `spawn_directory_*` ikut membuka
    // koneksi. Kalau router-nya belum berdiri, ada jendela di mana kita sudah mengetuk pintu
    // orang sementara pintu kita sendiri belum menerima `GOSSIP_ALPN` (dan sembilan ALPN lain).
    // Jendelanya pendek, tapi tak ada alasan menyisakannya sama sekali.
    let _router = Router::builder(node.endpoint.clone())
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
        .accept(STREAM_ALPN, StreamProto { inang: node.clone() })
        .spawn();

    spawn_forwarders(node.clone());
    crate::tasks::spawn_resubscribe_known_topics(node.clone());
    crate::tasks::spawn_gossip_health(node.clone());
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
        // Segmen statis didahulukan matchit di atas `{id}` — pola yang sudah terbukti oleh
        // `/blobs/pull` yang hidup berdampingan dgn `/blobs/{id}` sejak awal.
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
        .layer(cors_layer(&args.allow_origin))
        .with_state(node);

    let listener = tokio::net::TcpListener::bind(args.addr)
        .await
        .with_context(|| format!("listen {}", args.addr))?;
    info!(addr = %args.addr, "p2pd HTTP listening");
    axum::serve(listener, app).await.context("serve http")?;
    Ok(())
}
