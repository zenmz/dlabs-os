//! Periodic background tasks: presence heartbeat, one-shot directory bootstrap, periodic directory discovery,
//! contact-sync, mailbox retry/sweep, feed quarantine sweep. All best-effort and domain-blind.

use std::time::Duration;

use tracing::{info, warn};

use iroh::{EndpointId, Watcher};
use rand_core::{OsRng, RngCore};
use serde_json::json;

use crate::diagnostics::PING_ALPN;
use crate::mailbox::deliver_to_recipient;
use crate::settings::Settings;
use crate::state::{NeighborInfo, Node};
use crate::util::{emit, now_ms};

/// Contacts updated within this window count as fresh (via direct sync or CRDT gossip); maintenance skips them
/// so peers do not reconnect to every contact each tick.
pub(crate) const CONTACT_FRESH_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// Same as BOOTSTRAP_CONCURRENCY, already proven safe.
const MAINTENANCE_CONCURRENCY: usize = 10;
/// Same as BOOTSTRAP_CONNECT_TIMEOUT, so a slow/dead peer cannot hold a slot forever.
const MAINTENANCE_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Cap on expired (non-pin) contacts processed per tick, regardless of how many are expired, so a 60s tick
/// always finishes in bounded time on a large directory: the backlog drains oldest-first. With concurrency 10
/// and timeout 15s, a batch of 50 is ~75s worst case.
const MAINTENANCE_EXPIRED_BATCH: usize = 50;

/// Epidemic anti-entropy: random known contacts (fresh or expired) synced per tick, complementing expired-only
/// re-sync. Small fan-out; since sync is digest-first and cheap, changes reach the whole mesh in O(log N) rounds.
const ANTIENTROPY_SAMPLE_SIZE: usize = 4;

/// Heartbeat interval to the presence CF KV. Workers KV free tier allows 1000 writes/day and each heartbeat is
/// 2 puts, so 60s would exceed it alone; 1 hour = 48 writes/day/daemon. The Worker KV TTL
/// (`presence-worker/src/index.js`) must stay looser than this interval; change both together.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Short retry/poll interval while presence preconditions (`presence_url` + `presence_name`) are incomplete; used
/// by `spawn_presence_heartbeat` and `spawn_directory_bootstrap`. Safe against spamming the presence server:
/// it only happens while config.json is not ready, i.e. before any POST attempt. A failed POST does not
/// trigger short retry.
const PRESENCE_RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// Broadcasts our handle to the presence cache every `HEARTBEAT_INTERVAL` (when presence_url is set), and
/// rewrites our own `nickname` into `ContactStore` each tick so a Settings change propagates without a restart.
///
/// Adaptive sleep: if preconditions are incomplete this iteration, sleep briefly (`PRESENCE_RETRY_INTERVAL`)
/// and re-read Settings; sleep fully only after an attempt happened.
pub(crate) fn spawn_presence_heartbeat(node: Node) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            let cfg = Settings::load(&node.config_path);
            // Effective name = `config.presence_name` override, or our own nickname seeded in ContactStore (`prepare_local`),
            // so a fresh node registers without waiting for Laravel to write `presence_name`.
            let name = {
                let mut store = node.contacts.lock().await;
                let cfg_name = cfg.presence_name.clone().filter(|s| !s.is_empty());
                if let Some(ref n) = cfg_name {
                    if store
                        .upsert_nickname(&node.self_id, n, now_ms())
                        .and_then(|_| store.save())
                        .is_err()
                    {
                        warn!("failed to update own nickname in ContactStore");
                    }
                }
                cfg_name.or_else(|| store.nickname_of(&node.self_id))
            };
            match (cfg.presence_url.filter(|s| !s.is_empty()), name) {
                (Some(url), Some(handle)) => {
                    // Preconditions complete: attempt POST (best-effort, silent-fail), then sleep fully. A failed POST does not short-retry.
                    let _ = client
                        .post(format!("{url}/heartbeat"))
                        .json(&serde_json::json!({ "endpoint_id": node.self_id, "handle": handle }))
                        .send()
                        .await;
                    tokio::time::sleep(HEARTBEAT_INTERVAL).await;
                }
                _ => {
                    // Preconditions incomplete (config.json not ready): short retry, no POST attempt, so no spam vector.
                    tokio::time::sleep(PRESENCE_RETRY_INTERVAL).await;
                }
            }
        }
    });
}

/// Every 60s: sync the directory to auto-connect contacts (pins, always full) and expired contacts (capped by
/// `MAINTENANCE_EXPIRED_BATCH`, oldest first), forward mailbox messages to reachable recipients, sweep expired
/// messages and feed quarantine.
pub(crate) fn spawn_maintenance(node: Node) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;

            {
                let mut store = node.contacts.lock().await;
                if store.ensure_own().unwrap_or(false) {
                    let _ = store.save();
                    emit(&node.events, json!({ "type": "contacts" }));
                }
            }

            let (contacts, mut expired, pinned, unresolved): (
                Vec<String>,
                Vec<(i64, String)>,
                Vec<String>,
                Vec<String>,
            ) = {
                let mut store = node.contacts.lock().await;
                let now = now_ms();
                let all: Vec<_> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.endpoint_id != node.self_id)
                    .collect();
                let contacts = all.iter().map(|c| c.endpoint_id.clone()).collect();
                // Contacts whose identity is unresolved (null enc_pubkey), e.g. the initial sync failed while the peer was
                // offline: retry every tick instead of waiting for expiry (30 days).
                let unresolved = all
                    .iter()
                    .filter(|c| c.enc_pubkey.is_none())
                    .map(|c| c.endpoint_id.clone())
                    .collect();
                let expired = all
                    .into_iter()
                    .filter(|c| now.saturating_sub(c.updated_at) > CONTACT_FRESH_MS)
                    .map(|c| (c.updated_at, c.endpoint_id))
                    .collect();
                let pinned = node.pins.lock().await.list();
                (contacts, expired, pinned, unresolved)
            };
            expired.sort_by_key(|(ts, _)| *ts); // paling basi duluan → backlog tuntas merata lintas tick

            let pinned_set: std::collections::BTreeSet<String> = pinned.into_iter().collect();
            let mut targets: std::collections::BTreeSet<String> = pinned_set.clone();
            // Pins are always synced in full (small); expired non-pins are capped by MAINTENANCE_EXPIRED_BATCH, oldest first.
            for (_, id) in expired
                .into_iter()
                .filter(|(_, id)| !pinned_set.contains(id))
                .take(MAINTENANCE_EXPIRED_BATCH)
            {
                targets.insert(id);
            }
            // Unresolved contacts (null enc_pubkey): safety net if the initial sync on add failed. Same batch cap, deduped via BTreeSet.
            for id in unresolved
                .into_iter()
                .filter(|id| !pinned_set.contains(id))
                .take(MAINTENANCE_EXPIRED_BATCH)
            {
                targets.insert(id);
            }
            // Epidemic anti-entropy: a small random sample of ALL known contacts so changes (e.g. nickname override) converge
            // across the mesh instead of sticking for 30 days. Duplicates in the sample just shrink it.
            if !contacts.is_empty() {
                for _ in 0..ANTIENTROPY_SAMPLE_SIZE {
                    let idx = (OsRng.next_u32() as usize) % contacts.len();
                    targets.insert(contacts[idx].clone());
                }
            }
            info!(
                pinned = pinned_set.len(),
                targets = targets.len(),
                "maintenance tick: starting contact-sync"
            );
            sync_bounded(&node, targets.into_iter().collect()).await;

            // Liveness: seed new contacts, prune deleted ones, then probe some contacts untouched by other paths.
            probe_liveness(&node, &contacts, &pinned_set).await;

            // Dust GC: permanently remove long-dead unpinned/unnamed contacts; Automerge tombstones propagate via sync.
            gc_dead_contacts(&node, &contacts, &pinned_set).await;

            // Mailbox: forward stored messages to reachable recipients.
            for id in &contacts {
                for wire in node.mailbox_outbox.list_pending_for_recipient(id) {
                    let _ = deliver_to_recipient(&node, id, &wire).await;
                }
            }

            let now = now_ms();
            let m = node.mailbox_outbox.sweep_expired(now);
            let i = node.mailbox_inbox.sweep_expired(now);
            let q = node.feed_store.sweep_quarantine_expired(now);
            if m > 0 || i > 0 || q > 0 {
                tracing::info!(
                    mailbox_expired = m,
                    mailbox_inbox_expired = i,
                    feed_quarantine_expired = q,
                    "periodic sweep"
                );
            }
        }
    });
}

/// Contacts proven alive/dead per tick by a dedicated probe. Small: each probe is an extra dial on top of `sync_bounded`.
const LIVENESS_PROBE_BATCH: usize = 8;
/// Max concurrent probes; half of `GHOST_PROBE_CONCURRENCY` since this shares a tick with contact-sync.
const LIVENESS_PROBE_CONCURRENCY: usize = 4;
/// One budget covering connect+ping, same as `GHOST_PROBE_TIMEOUT`.
const LIVENESS_PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// Liveness sweep: seed `first_seen` for new contacts, prune deleted ones, then probe the `LIVENESS_PROBE_BATCH`
/// contacts untouched the longest.
///
/// Candidates exclude pinned and online: pins are proven by `spawn_pin_keepalive` every 20s and online ones by
/// gossip traffic. What remains is the ghost-prone population: directory entries nobody ever interacted with.
///
/// The sweep is ordered, not random: a random sample of 4/tick gives each contact ~1.15 chances/day at N=5000, so
/// full coverage (~7.4 days) exceeds the 24h TTL and live contacts could expire unprobed. Round-robin on
/// `last_probe_ms` brings full coverage to N/8 ticks.
///
/// `seed_known`/`flush` run only here, deliberately not in the GET handler (see liveness.rs).
async fn probe_liveness(
    node: &Node,
    contacts: &[String],
    pinned: &std::collections::BTreeSet<String>,
) {
    // `contacts` comes from `store.list().unwrap_or_default()`; a transient error makes it empty and
    // `retain_known(empty)` would drop and persist the whole map (first_seen reset, fail_streak lost). Returning
    // early is safe either way: an empty directory has nothing to probe.
    if contacts.is_empty() {
        return;
    }
    let now = now_ms();
    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    let sasaran = {
        let mut lv = node.liveness.lock().await;
        lv.seed_known(contacts, now);
        lv.retain_known(&contacts.iter().cloned().collect());
        let kandidat: Vec<String> = contacts
            .iter()
            .filter(|id| !pinned.contains(*id) && !online.contains(*id))
            .cloned()
            .collect();
        lv.probe_targets(&kandidat, LIVENESS_PROBE_BATCH)
    }; // lock dilepas SEBELUM dial — probe bisa makan 8 detik per peer.

    // Results are collected first and recorded later; see the "our own network" guard below.
    let mut hasil: Vec<(String, bool)> = Vec::with_capacity(sasaran.len());
    for chunk in sasaran.chunks(LIVENESS_PROBE_CONCURRENCY) {
        let mut tugas = Vec::with_capacity(chunk.len());
        for raw in chunk {
            let Ok(id) = raw.parse::<EndpointId>() else {
                // Garbage endpoint_id in the directory is unreachable by anyone; the verdict is network-independent, so record it now.
                crate::liveness::mark_fail(node, raw).await;
                continue;
            };
            let n = node.clone();
            let kunci = raw.clone();
            tugas.push(tokio::spawn(async move {
                let probe = async {
                    match n.endpoint.connect(id, PING_ALPN).await {
                        Ok(conn) => ping_conn(&conn).await,
                        Err(_) => false,
                    }
                };
                let hidup = matches!(
                    tokio::time::timeout(LIVENESS_PROBE_TIMEOUT, probe).await,
                    Ok(true)
                );
                (kunci, hidup)
            }));
        }
        for t in tugas {
            if let Ok(r) = t.await {
                hasil.push(r);
            }
        }
    }

    // GUARD: it is OUR network that is down, not theirs. `fail_streak` records our dial failures, not their death. If
    // our uplink is down for hours, every tick would fail the whole batch and eventually wipe the directory. So when a
    // tick yields no proof of life AND no peer is online, discard its results instead of treating them as verdicts.
    let ada_sukses = hasil.iter().any(|(_, hidup)| *hidup);
    if !hasil.is_empty() && !ada_sukses && online.is_empty() {
        warn!(
            diprobe = hasil.len(),
            "probe liveness: nol bukti hidup & nol peer online — dianggap jaringan kita yang \
             bermasalah, vonis tick ini dibuang"
        );
        return;
    }
    for (kunci, hidup) in hasil {
        if hidup {
            crate::liveness::mark_alive(node, &kunci).await;
        } else {
            crate::liveness::mark_fail(node, &kunci).await;
        }
    }

    let mut lv = node.liveness.lock().await;
    if let Err(e) = lv.flush() {
        warn!(error = %e, "failed to persist liveness.json");
    }
}

/// Max contacts permanently removed by Dust GC per 60s maintenance tick (bounds churn and protects against clock/network anomalies).
const MAX_GC_PER_TICK: usize = 20;

/// Permanently removes dead contacts from `ContactStore` (producing Automerge delete tombstones that spread across the mesh).
/// Exempts `self_id`, currently `online` peers, `lan_neighbors`, `pinned` contacts, and contacts with a `local_name`.
async fn gc_dead_contacts(
    node: &Node,
    contacts: &[String],
    pinned: &std::collections::BTreeSet<String>,
) {
    if !node.liveness_policy.gc_enabled || contacts.is_empty() {
        return;
    }
    let now = now_ms();
    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    let lan: std::collections::HashSet<String> =
        node.lan_neighbors.lock().await.keys().cloned().collect();
    let named = node.local_names.lock().await.keys();
    let snapshot = node.liveness.lock().await.snapshot();

    let mut eligible: Vec<(i64, i64, String)> = contacts
        .iter()
        .filter(|id| {
            *id != &node.self_id
                && !pinned.contains(*id)
                && !online.contains(*id)
                && !lan.contains(*id)
                && !named.contains(*id)
        })
        .filter_map(|id| {
            let entry = snapshot.get(id);
            crate::liveness::is_gc_eligible(entry, now, node.liveness_policy).then(|| {
                let e = entry.unwrap();
                (e.last_ok_ms, e.first_seen_ms, id.clone())
            })
        })
        .collect();

    if eligible.is_empty() {
        return;
    }
    // Oldest dead contacts first so the backlog drains deterministically.
    eligible.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let batch: Vec<String> = eligible
        .into_iter()
        .take(MAX_GC_PER_TICK)
        .map(|(_, _, id)| id)
        .collect();

    let removed = {
        let mut store = node.contacts.lock().await;
        let removed = store.remove_many(&batch);
        if !removed.is_empty() {
            if let Err(e) = store.save() {
                warn!(error = %e, "gc: failed to save contacts after removal");
                return;
            }
        }
        removed
    };

    if removed.is_empty() {
        return;
    }

    {
        let mut trust = node.trust.lock().await;
        for id in &removed {
            if trust.is_trusted(id) {
                let _ = trust.set(id, false);
            }
        }
    }
    {
        let mut lv = node.liveness.lock().await;
        for id in &removed {
            lv.forget(id);
        }
        if let Err(e) = lv.flush() {
            warn!(error = %e, "gc: failed to flush liveness.json");
        }
    }

    for id in &removed {
        info!(peer = %id, "gc: auto-deleted dead contact (tombstone will propagate via sync)");
    }
    emit(&node.events, json!({ "type": "contacts" }));
}

/// Dial+sync contact-sync to `ids` with concurrency `MAINTENANCE_CONCURRENCY` and per-candidate timeout
/// `MAINTENANCE_CONNECT_TIMEOUT`; same JoinSet pattern as `spawn_directory_bootstrap` but without straggler-swap
/// (that is specific to the one-shot time-boxed bootstrap).
async fn sync_bounded(node: &Node, ids: Vec<String>) {
    let mut pool: std::collections::VecDeque<String> = ids.into_iter().collect();
    let mut set: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();

    fn spawn_one(set: &mut tokio::task::JoinSet<()>, node: Node, id: String) {
        set.spawn(async move {
            let Ok(peer) = id.parse() else {
                warn!(peer = %id, "contact-sync tick: invalid endpoint_id, skipping");
                return;
            };
            match tokio::time::timeout(
                MAINTENANCE_CONNECT_TIMEOUT,
                crate::contacts::sync_contacts_with_peer(&node, peer),
            )
            .await
            {
                // Liveness is recorded here, outside the `contacts` guard held by `sync_contacts_with_peer`: the `liveness` lock is a leaf, do not nest it.
                Ok(Ok(changed)) => {
                    info!(peer = %id, changed, "contact-sync tick succeeded");
                    crate::liveness::mark_alive(&node, &id).await;
                }
                Ok(Err(e)) => {
                    warn!(peer = %id, error = %e, "contact-sync tick failed");
                    crate::liveness::mark_fail(&node, &id).await;
                }
                Err(_) => {
                    warn!(peer = %id, "contact-sync tick timeout");
                    crate::liveness::mark_fail(&node, &id).await;
                }
            }
        });
    }

    for _ in 0..MAINTENANCE_CONCURRENCY {
        let Some(id) = pool.pop_front() else { break };
        spawn_one(&mut set, node.clone(), id);
    }
    while set.join_next().await.is_some() {
        if let Some(id) = pool.pop_front() {
            spawn_one(&mut set, node.clone(), id);
        }
    }
}

/// Pushes our nickname immediately to relevant peers, on nickname change/first generation, instead of waiting for
/// the hourly heartbeat plus bounded maintenance sync. The caller already wrote the nickname to ContactStore; this
/// only pushes via contact-sync (`sync_bounded`). Targets = online + pinned + mDNS lan_neighbors, not the whole
/// directory. lan_neighbors are included because LAN peers bridged via mDNS are not necessarily gossip-connected
/// (contact-sync is a one-off dial), so a nickname generated after the initial sync would otherwise never reach
/// them. LAN peers are cheap to reach and the push is event-driven.
pub(crate) async fn push_self_nickname(node: &Node) {
    let mut targets: std::collections::BTreeSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    for id in node.pins.lock().await.list() {
        targets.insert(id);
    }
    for id in node.lan_neighbors.lock().await.keys() {
        targets.insert(id.clone());
    }
    targets.remove(&node.self_id);
    if targets.is_empty() {
        return;
    }
    info!(targets = targets.len(), "pushing nickname now to connected peers (online ∪ pinned ∪ LAN)");
    sync_bounded(node, targets.into_iter().collect()).await;
}


const PIN_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const PIN_DIAL_TIMEOUT: Duration = Duration::from_secs(15);

/// Light ping over an existing connection (PING_ALPN); `true` on "pong". Also keeps NAT/relay alive.
async fn ping_conn(conn: &iroh::endpoint::Connection) -> bool {
    let Ok((mut send, mut recv)) = conn.open_bi().await else {
        return false;
    };
    if send.write_all(b"ping").await.is_err() || send.finish().is_err() {
        return false;
    }
    matches!(recv.read_to_end(64).await, Ok(buf) if buf == b"pong")
}

/// Active transport path to the peer (direct/relay/mixed/unknown), read once from remote_info.
async fn pin_path(node: &Node, peer: EndpointId) -> String {
    let Some(info) = node.endpoint.remote_info(peer).await else {
        return "unknown".to_string();
    };
    let (mut d, mut r) = (false, false);
    for a in info.addrs() {
        if !matches!(a.usage(), iroh::endpoint::TransportAddrUsage::Active) {
            continue;
        }
        match a.addr() {
            iroh::TransportAddr::Ip(_) => d = true,
            iroh::TransportAddr::Relay(_) => r = true,
            _ => {}
        }
    }
    match (d, r) {
        (true, true) => "mixed",
        (true, false) => "direct",
        (false, true) => "relay",
        _ => "unknown",
    }
    .to_string()
}

/// Records pin link status; `true` if `connected` CHANGED (to trigger an emit).
async fn record_pin_link(node: &Node, id: &str, connected: bool, path: String) -> bool {
    let berubah = {
        let mut links = node.pinned_links.lock().await;
        let prev = links.get(id).map(|l| l.connected).unwrap_or(false);
        let entry = links.entry(id.to_string()).or_default();
        entry.connected = connected;
        entry.path = path;
        if connected {
            entry.last_ok = now_ms();
        }
        prev != connected
    }; // guard `pinned_links` DILEPAS sebelum menyentuh `liveness` (lock leaf).
    if connected {
        crate::liveness::mark_alive(node, id).await;
    }
    berubah
}

/// Keeps a LIVE connection to each auto-connect (pin) contact, unlike contact-sync which dials briefly
/// (`sync_bounded`). Holds the iroh `Connection` and pings every `PIN_KEEPALIVE_INTERVAL` (NAT/relay keep-alive),
/// emitting transitions via the `pin_status` event (consumed by the frontend). Pins are a small bounded set, so
/// persistent connections are fine; never the whole directory.
pub(crate) fn spawn_pin_keepalive(node: Node) {
    tokio::spawn(async move {
        let mut conns: std::collections::HashMap<String, iroh::endpoint::Connection> =
            std::collections::HashMap::new();
        loop {
            tokio::time::sleep(PIN_KEEPALIVE_INTERVAL).await;
            let pinned: std::collections::BTreeSet<String> = node
                .pins
                .lock()
                .await
                .list()
                .into_iter()
                .filter(|id| id != &node.self_id)
                .collect();

            // Drop the connection and status of pins that were removed.
            let stale: Vec<String> = conns
                .keys()
                .filter(|id| !pinned.contains(*id))
                .cloned()
                .collect();
            for id in stale {
                conns.remove(&id);
                node.pinned_links.lock().await.remove(&id);
                emit(&node.events, json!({ "type": "pin_status", "peer": id, "connected": false }));
            }

            for id in &pinned {
                let Ok(peer) = id.parse::<EndpointId>() else {
                    continue;
                };
                // Reuse the live connection if ping still passes; else redial and hold.
                let mut connected = false;
                if let Some(conn) = conns.get(id) {
                    if ping_conn(conn).await {
                        connected = true;
                    } else {
                        conns.remove(id);
                    }
                }
                if !connected {
                    if let Ok(Ok(conn)) = tokio::time::timeout(
                        PIN_DIAL_TIMEOUT,
                        node.endpoint.connect(peer, PING_ALPN),
                    )
                    .await
                    {
                        if ping_conn(&conn).await {
                            conns.insert(id.clone(), conn);
                            connected = true;
                        }
                    }
                }
                let path = if connected {
                    pin_path(&node, peer).await
                } else {
                    "unknown".to_string()
                };
                if record_pin_link(&node, id, connected, path).await {
                    emit(
                        &node.events,
                        json!({ "type": "pin_status", "peer": id, "connected": connected }),
                    );
                }
            }
        }
    });
}

/// Once at boot: read every doc ever joined (`{topic}.automerge` files in `docs_dir`) and resubscribe its gossip,
/// so conversations keep receiving and syncing even if whatever triggered the join no longer runs. Subscriptions
/// are in-memory (`node.topics`, see fabric.rs); without this, a restart forgets them. Domain-blind: a topic is
/// just a file name; bootstrap dials all known contacts.
pub(crate) fn spawn_resubscribe_known_topics(node: Node) {
    tokio::spawn(async move {
        let (docs, feeds) = resubscribe_missing_topics(&node).await;
        info!(docs, feeds, "resubscribe of topics from disk done");
    });
}

/// Subscribes topics that have traces on disk but are missing from `node.topics`. Returns (docs, feeds) newly subscribed.
///
/// Called at boot and on every `spawn_gossip_health` tick: `reader_cleanup` removes an entry when its reader dies,
/// and without periodic healing one transient gossip error would drop the subscription for the rest of the process,
/// leaving `feed_append` to store locally without broadcasting.
async fn resubscribe_missing_topics(node: &Node) -> (usize, usize) {
    let mut doc_topics = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&node.docs_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("automerge") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                doc_topics.push(stem.to_string());
            }
        }
    }
    let feed_topics = node.feed_store.list_feeds();
    if doc_topics.is_empty() && feed_topics.is_empty() {
        return (0, 0);
    }

    let known: std::collections::HashSet<String> =
        node.topics.lock().await.keys().cloned().collect();
    let wanted: Vec<(String, crate::state::TopicMode)> = doc_topics
        .into_iter()
        .map(|t| (t, crate::state::TopicMode::MergeDoc))
        .chain(
            feed_topics
                .into_iter()
                .map(|t| (t, crate::state::TopicMode::AppendFeed)),
        )
        .filter(|(t, _)| !known.contains(t))
        .collect();
    if wanted.is_empty() {
        return (0, 0);
    }

    let bootstrap = known_contact_ids(node).await;
    let (mut docs, mut feeds) = (0, 0);
    for (topic, mode) in &wanted {
        match crate::fabric::ensure_subscribed(node, topic, *mode, bootstrap.clone()).await {
            Ok(_) => match mode {
                crate::state::TopicMode::MergeDoc => docs += 1,
                _ => feeds += 1,
            },
            Err(e) => warn!(topic = %topic, error = %e, "resubscribe of topic from disk failed"),
        }
    }
    (docs, feeds)
}

/// All known contact endpoint_ids (minus self), used to bootstrap gossip dials.
async fn known_contact_ids(node: &Node) -> Vec<EndpointId> {
    let mut store = node.contacts.lock().await;
    store
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.endpoint_id != node.self_id)
        .filter_map(|c| c.endpoint_id.parse().ok())
        .collect()
}

/// Gossip health check interval, deliberately looser than the 60s maintenance tick because every rejoin dials contacts.
const GOSSIP_HEALTH_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Peers dialed per topic per tick, keeping fan-out bounded on a large directory.
const GOSSIP_HEALTH_DIAL_CAP: usize = 20;

/// Budget for ONE ghost probe, covering connect + ping together (two sequential timeouts would silently double it).
const GHOST_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// Max concurrent probes per tick. One probe per PEER, not per topic: the same peer appears in many topics.
const GHOST_PROBE_CONCURRENCY: usize = 8;
/// Consecutive silent ticks before a peer is dropped. TWO, not one: P2P reachability is asymmetric (an
/// inbound-only peer behind CGNAT can be alive while our dial back fails). Two ticks = ~10 minutes silent.
const GHOST_STRIKES_TO_DEAD: u8 = 2;
/// Pins whose keepalive succeeded more recently than this count as alive without a probe; ignoring that proof
/// could contradict `/pins/status` (`connected:true`) with presence (offline).
const PIN_LIVENESS_FRESH_MS: i64 = 60_000;

/// Drops peers recorded online that no longer answer anything.
///
/// `presence_down` is only triggered by iroh-gossip `NeighborDown`, which is not guaranteed: if the other process is
/// killed, `neighbor_down` may stay 0 and the presence entry persists forever. Here the claim is tested with the
/// pin keepalive tool (dial PING_ALPN + "pong"), and lying entries are dropped from ALL topics.
///
/// `online_peers` is not just display: `doc.rs` `join_doc` skips catch-up to peers missing there, `resync_topic`
/// uses it as its target list, and the frontend marks contacts offline. A wrong removal means DChat messages are not
/// pulled. Hence two consecutive silent ticks, and honoring liveness proof already held (pin keepalive).
///
/// `strikes` is owned by the caller (lives across ticks); peers that answer are removed from it.
async fn reap_ghost_presence(node: &Node, strikes: &mut std::collections::HashMap<String, u8>) {
    let mulai_tick = now_ms();
    let kandidat: Vec<String> = node.online_peer_ids().await;
    if kandidat.is_empty() {
        strikes.clear();
        return;
    }
    // Peers whose pin keepalive just succeeded need no disturbance.
    let pin_segar: std::collections::HashSet<String> = {
        let batas = now_ms() - PIN_LIVENESS_FRESH_MS;
        let links = node.pinned_links.lock().await;
        links
            .iter()
            .filter(|(_, l)| l.connected && l.last_ok >= batas)
            .map(|(id, _)| id.clone())
            .collect()
    };

    let mut mati: Vec<EndpointId> = Vec::new();
    for chunk in kandidat.chunks(GHOST_PROBE_CONCURRENCY) {
        let mut tugas = Vec::with_capacity(chunk.len());
        for raw in chunk {
            let Ok(id) = raw.parse::<EndpointId>() else {
                continue;
            };
            if pin_segar.contains(raw) {
                strikes.remove(raw);
                continue;
            }
            let n = node.clone();
            tugas.push(tokio::spawn(async move {
                let probe = async {
                    match n.endpoint.connect(id, PING_ALPN).await {
                        Ok(conn) => ping_conn(&conn).await,
                        Err(_) => false,
                    }
                };
                let hidup = matches!(
                    tokio::time::timeout(GHOST_PROBE_TIMEOUT, probe).await,
                    Ok(true)
                );
                (id, hidup)
            }));
        }
        for t in tugas {
            let Ok((id, hidup)) = t.await else { continue };
            let kunci = id.to_string();
            // This PING_ALPN probe already runs every 5 minutes; its result is free liveness proof, so record it.
            if hidup {
                crate::liveness::mark_alive(node, &kunci).await;
                strikes.remove(&kunci);
                continue;
            }
            // Deliberately NO `mark_fail` here. Reaper candidates are peers gossip says are online; a failed dial back is the
            // asymmetric-reachability case the reaper honors with two strikes. Counting it in fail_streak would give
            // inbound-only peers a full streak and hide them the moment the reaper removes them from `online_peers`.
            let n = strikes.entry(kunci).or_insert(0);
            *n = n.saturating_add(1);
            if *n >= GHOST_STRIKES_TO_DEAD {
                mati.push(id);
            }
        }
    }
    // Peers no longer online (removed by another path) need no strike memory.
    strikes.retain(|id, _| kandidat.contains(id));

    if mati.is_empty() {
        return;
    }
    // The verdict is based on a snapshot taken up to tens of seconds ago. A gossip message may have ARRIVED during the
    // probe (`Received` -> `presence_up` refreshes the stamp); received bytes are stronger proof than a failed outbound
    // dial, so anyone seen after this tick began is spared.
    let terlihat = node.presence_seen.lock().await;
    mati.retain(|id| terlihat.get(&id.to_string()).copied().unwrap_or(0) < mulai_tick);
    drop(terlihat);
    if mati.is_empty() {
        return;
    }
    for id in &mati {
        strikes.remove(&id.to_string());
    }
    // Remove from each topic via the same presence path as `NeighborDown`, so SSE `presence offline` still reaches the UI.
    let topics: Vec<String> = {
        let map = node.online_peers.lock().await;
        map.keys().cloned().collect()
    };
    for id in &mati {
        for topic in &topics {
            let ada = {
                let map = node.online_peers.lock().await;
                map.get(topic)
                    .map(|s| s.contains(&id.to_string()))
                    .unwrap_or(false)
            };
            if ada {
                crate::fabric::presence_down(node, topic, *id).await;
            }
        }
    }
    warn!(
        jumlah = mati.len(),
        "gossip health: ghost neighbors dropped (no ping answer, NeighborDown never arrived)"
    );
}

const RELAY_WATCH_INTERVAL: Duration = Duration::from_secs(30);
/// How long no home relay may be connected before the DNS view is rebuilt.
const RELAY_DOWN_BEFORE_RESET: Duration = Duration::from_secs(90);
const RELAY_RESET_BACKOFF: Duration = Duration::from_secs(300);

/// A reset is due once the relay has been down long enough and the previous reset is old enough.
pub(crate) fn relay_reset_due(down_for: Duration, since_last_reset: Option<Duration>) -> bool {
    down_for >= RELAY_DOWN_BEFORE_RESET && since_last_reset.is_none_or(|d| d >= RELAY_RESET_BACKOFF)
}

/// Rebuilds the DNS resolver when no relay connects for a while.
///
/// iroh only resets its resolver on a network change it detects itself. After moving between networks the node can keep
/// asking the old network's DNS, which may filter iroh domains (e.g. FortiGuard SDNS answers with its block page, whose
/// self-signed CA certificate then fails TLS as `CaUsedAsEndEntity`); relay and pkarr stay down until restart.
pub(crate) fn spawn_relay_watchdog(node: Node) {
    tokio::spawn(async move {
        let mut down_since: Option<std::time::Instant> = None;
        let mut last_reset: Option<std::time::Instant> = None;
        loop {
            tokio::time::sleep(RELAY_WATCH_INTERVAL).await;
            if Settings::load(&node.config_path).relay_disabled() {
                down_since = None;
                continue;
            }
            let status = node.endpoint.home_relay_status().get();
            if status.iter().any(|s| s.is_connected()) {
                if down_since.take().is_some() {
                    info!("relay watchdog: relay connected again");
                }
                continue;
            }
            let now = std::time::Instant::now();
            let since = *down_since.get_or_insert(now);
            if !relay_reset_due(now - since, last_reset.map(|t| now - t)) {
                continue;
            }
            let error = status
                .iter()
                .find_map(|s| s.last_error().map(|e| e.to_string()))
                .unwrap_or_else(|| "no home relay".into());
            warn!(down_secs = (now - since).as_secs(), %error, "relay watchdog: no relay connected, resetting DNS and signalling a network change");
            if let Ok(resolver) = node.endpoint.dns_resolver() {
                resolver.reset();
            }
            node.endpoint.network_change().await;
            last_reset = Some(now);
        }
    });
}

/// Swarm membership safety net: subscribed topics with ZERO neighbors are rejoined.
///
/// Covers the case resubscribe-at-boot cannot: both peers stay alive but gossip membership silently dies (network
/// partition, relay drop, `Lagged`, peer restart). `NeighborDown` never fires and bootstrap peers are frozen at
/// `subscribe`. `join_peers` is idempotent in iroh-gossip, so repeated calls are safe.
pub(crate) fn spawn_gossip_health(node: Node) {
    tokio::spawn(async move {
        // Per-peer consecutive-silence counts, living for the process. Local to this task: no other reader, so no need for `Node` or a lock.
        let mut ghost_strikes: std::collections::HashMap<String, u8> =
            std::collections::HashMap::new();
        loop {
            tokio::time::sleep(GOSSIP_HEALTH_INTERVAL).await;

            // (1) Re-subscribe subscriptions MISSING from the registry (`reader_cleanup` removes entries when a reader dies;
            // without this `feed_append` silently stops broadcasting). First on purpose: rejoining a topic list is pointless
            // if the topic is not in it.
            let (docs, feeds) = resubscribe_missing_topics(&node).await;
            if docs + feeds > 0 {
                warn!(docs, feeds, "gossip health: missing subscriptions restored");
            }

            // (2) Drop GHOST neighbors before judging "topic without neighbors": iroh-gossip does not always send `NeighborDown`
            // when the other process dies, so `/presence/online` keeps dead peers, `resync_topic` and doc catch-up dial
            // corpses, and genuinely quiet topics are never rejoined.
            reap_ghost_presence(&node, &mut ghost_strikes).await;

            // (3) Topics that exist but have no neighbors: redial bootstrap.
            let lonely: Vec<(String, iroh_gossip::api::GossipSender)> = {
                let topics = node.topics.lock().await;
                let online = node.online_peers.lock().await;
                topics
                    .iter()
                    .filter(|(t, _)| online.get(*t).map(|s| s.is_empty()).unwrap_or(true))
                    .map(|(t, (s, _, _))| (t.clone(), s.clone()))
                    .collect()
            };
            if lonely.is_empty() {
                continue;
            }

            let mut bootstrap = known_contact_ids(&node).await;
            if bootstrap.is_empty() {
                continue;
            }
            if bootstrap.len() > GOSSIP_HEALTH_DIAL_CAP {
                // Random sample, not a head slice: contacts at the tail of the list still get turns on later ticks.
                for i in (1..bootstrap.len()).rev() {
                    let j = (OsRng.next_u32() as usize) % (i + 1);
                    bootstrap.swap(i, j);
                }
                bootstrap.truncate(GOSSIP_HEALTH_DIAL_CAP);
            }

            for (topic, sender) in lonely {
                match sender.join_peers(bootstrap.clone()).await {
                    Ok(_) => info!(
                        topic = %topic,
                        peers_dialed = bootstrap.len(),
                        "gossip health: rejoining topic with no neighbors"
                    ),
                    Err(e) => {
                        warn!(topic = %topic, error = %e, "gossip health: rejoin failed")
                    }
                }
            }
        }
    });
}

const BOOTSTRAP_CONCURRENCY: usize = 10;
const BOOTSTRAP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const BOOTSTRAP_WALL_CLOCK_BUDGET: Duration = Duration::from_secs(120);

#[derive(serde::Deserialize)]
struct PresenceCandidate {
    endpoint_id: String,
}

/// Runs ONCE (not a loop), only when this node is online for the first time (no peer contacts yet). Finds online
/// candidates via presence CF KV (`GET {presence_url}/presence/list`), then connects and really syncs
/// (`sync_contacts_with_peer`, two-way CRDT merge) with up to 10 candidates in parallel; KV is only a bridge to find
/// candidates. Candidates much slower than the rest (with others left) are aborted and replaced; with fewer than
/// 10 online candidates all run as-is without swapping.
pub(crate) fn spawn_directory_bootstrap(node: Node) {
    tokio::spawn(async move {
        let already_known = {
            let mut store = node.contacts.lock().await;
            store
                .list()
                .unwrap_or_default()
                .into_iter()
                .any(|c| c.endpoint_id != node.self_id)
        };
        if already_known {
            return; // already bootstrapped (or contact added manually).
        }

        // Tolerates the boot race (EVENT-DRIVEN): on a fresh container `p2pd` spawns this task within seconds, but Laravel
        // writes `config.json` (`writeDaemonConfig()`) tens to hundreds of seconds later (measured 18s vs 112/131s).
        // Returning permanently on an empty `presence_url` would mean a slow-booting node never bootstraps. Instead WAIT for
        // the `config_ready` event (Laravel notifies via `POST /config/nickname/refresh` right after writing config) OR poll
        // every `PRESENCE_RETRY_INTERVAL` as a lost-wakeup net, with no time limit. If presence is genuinely unconfigured
        // the 5s poll runs forever, but it is a pure `Settings::load` disk read with no network, like the heartbeat loop.
        let url = loop {
            let cfg = Settings::load(&node.config_path);
            if let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) {
                break url;
            }
            // ContactStore filled while waiting (mDNS bridge/manual): presence bootstrap is moot, so self-cancel.
            let still_empty = {
                let mut store = node.contacts.lock().await;
                !store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .any(|c| c.endpoint_id != node.self_id)
            };
            if !still_empty {
                return;
            }
            tokio::select! {
                _ = node.config_ready.notified() => {}
                _ = tokio::time::sleep(PRESENCE_RETRY_INTERVAL) => {}
            }
        };

        let client = reqwest::Client::new();
        let candidates: Vec<String> = match client.get(format!("{url}/presence/list")).send().await
        {
            Ok(resp) => resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("candidates").cloned())
                .and_then(|v| serde_json::from_value::<Vec<PresenceCandidate>>(v).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.endpoint_id)
                .filter(|id| id != &node.self_id)
                .collect(),
            Err(e) => {
                warn!(error = %e, "directory bootstrap: failed to fetch presence candidates");
                return;
            }
        };
        if candidates.is_empty() {
            return;
        }

        fn spawn_candidate(
            set: &mut tokio::task::JoinSet<(String, Result<Duration, ()>)>,
            inflight: &mut std::collections::HashMap<String, (tokio::time::Instant, tokio::task::AbortHandle)>,
            node: &Node,
            id: String,
        ) {
            let node = node.clone();
            let id_for_task = id.clone();
            let started = tokio::time::Instant::now();
            let handle = set.spawn(async move {
                let peer = match id_for_task.parse() {
                    Ok(p) => p,
                    Err(_) => return (id_for_task, Err(())),
                };
                let res = tokio::time::timeout(
                    BOOTSTRAP_CONNECT_TIMEOUT,
                    crate::contacts::sync_contacts_with_peer(&node, peer),
                )
                .await;
                match res {
                    Ok(Ok(_bytes)) => (id_for_task, Ok(started.elapsed())),
                    _ => (id_for_task, Err(())),
                }
            });
            inflight.insert(id, (started, handle));
        }

        let deadline = tokio::time::Instant::now() + BOOTSTRAP_WALL_CLOCK_BUDGET;
        let mut pool: std::collections::VecDeque<String> = candidates.into_iter().collect();
        let mut set: tokio::task::JoinSet<(String, Result<Duration, ()>)> =
            tokio::task::JoinSet::new();
        let mut inflight: std::collections::HashMap<
            String,
            (tokio::time::Instant, tokio::task::AbortHandle),
        > = std::collections::HashMap::new();
        let mut completed: Vec<Duration> = Vec::new();

        for _ in 0..BOOTSTRAP_CONCURRENCY {
            let Some(id) = pool.pop_front() else { break };
            spawn_candidate(&mut set, &mut inflight, &node, id);
        }

        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        loop {
            if set.is_empty() || tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::select! {
                joined = set.join_next() => {
                    let Some(Ok((id, res))) = joined else { continue };
                    inflight.remove(&id);
                    if let Ok(elapsed) = res {
                        completed.push(elapsed);
                    }
                    if let Some(next) = pool.pop_front() {
                        spawn_candidate(&mut set, &mut inflight, &node, next);
                    }
                }
                _ = ticker.tick() => {
                    // A running candidate far slower than finished ones (>3x median) with pool left: abort for real and swap in a new
                    // one. Needs at least 3 comparison samples so the median is stable.
                    if completed.len() < 3 || pool.is_empty() {
                        continue;
                    }
                    let mut sorted = completed.clone();
                    sorted.sort();
                    let threshold = sorted[sorted.len() / 2] * 3;
                    let stragglers: Vec<String> = inflight
                        .iter()
                        .filter(|(_, (started, _))| started.elapsed() > threshold)
                        .map(|(id, _)| id.clone())
                        .collect();
                    for id in stragglers {
                        if pool.is_empty() {
                            break;
                        }
                        if let Some((_, handle)) = inflight.remove(&id) {
                            handle.abort();
                        }
                        if let Some(next) = pool.pop_front() {
                            spawn_candidate(&mut set, &mut inflight, &node, next);
                        }
                    }
                }
            }
        }
        let synced = completed.len();
        set.abort_all();

        tracing::info!(
            synced,
            "initial directory bootstrap done; contacts keep spreading via the maintenance tick"
        );
    });
}

/// Dedup window for mDNS bridge dials: `DiscoveryEvent::Discovered` can fire repeatedly (periodic re-announce) and
/// each would redial. 5 minutes is sparse enough without blocking a legitimate re-sync when a peer reappears.
const MDNS_REDIAL_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Max concurrent mDNS bridge dials, in case many neighbors appear at once on one LAN. Small: neighbors per
/// broadcast domain are few.
const MDNS_SYNC_CONCURRENCY: usize = 4;

/// mDNS stream consumer (`DiscoveryEvent`) + mDNS->ContactStore BRIDGE. Without the bridge, two LAN peers see each
/// other in `/lan/neighbors` but their `ContactStore`s stay empty. On each discovered neighbor: (1) update
/// `lan_neighbors`, (2) trigger `sync_contacts_with_peer` (best-effort, silent-fail), so LAN contacts enter
/// `ContactStore` automatically, independent of the presence server and boot race.
///
/// Anti-spam: dedup via `MDNS_REDIAL_WINDOW` and skip contacts already fresh (`enc_pubkey` resolved); concurrency
/// bounded by `MDNS_SYNC_CONCURRENCY`. Bridged contacts are marked TRUSTED: meeting via mDNS is proof of physical
/// co-location (see the `via_mdns` gate in `contacts.rs::upsert_contact`). Trust is LOCAL (trust.rs), not CRDT-synced.
/// This task OWNS the `mdns` handle (drop = discovery stops), so it must live for the process.
pub(crate) fn spawn_mdns_bridge(node: Node, mdns: iroh_mdns_address_lookup::MdnsAddressLookup) {
    use iroh_mdns_address_lookup::DiscoveryEvent;
    use tokio_stream::StreamExt;
    tokio::spawn(async move {
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(MDNS_SYNC_CONCURRENCY));
        let mut last_dial: std::collections::HashMap<String, tokio::time::Instant> =
            std::collections::HashMap::new();
        let mut events = mdns.subscribe().await;
        while let Some(ev) = events.next().await {
            match ev {
                DiscoveryEvent::Discovered { endpoint_info, .. } => {
                    let id = endpoint_info.endpoint_id.to_string();
                    let name = endpoint_info.data.user_data().map(|u| u.to_string());
                    node.lan_neighbors.lock().await.insert(
                        id.clone(),
                        NeighborInfo {
                            endpoint_id: id.clone(),
                            name,
                            last_seen: now_ms(),
                        },
                    );

                    if id == node.self_id {
                        continue;
                    }
                    // An mDNS announce means this peer is alive on our LAN NOW.
                    crate::liveness::mark_alive(&node, &id).await;
                    // Meeting via mDNS = proof of physical co-location, so mark TRUSTED (see `via_mdns` gate in contacts.rs::upsert_contact).
                    // The is_trusted guard avoids a disk write on every re-announce. Trust is LOCAL (trust.rs), not broadcast to the swarm.
                    {
                        let mut trust = node.trust.lock().await;
                        if !trust.is_trusted(&id) {
                            match trust.set(&id, true) {
                                Ok(()) => info!(peer = %id, "mDNS bridge: marked trusted (LAN encounter)"),
                                Err(e) => warn!(peer = %id, error = %e, "mDNS bridge: failed to set trusted"),
                            }
                        }
                    }
                    // Dedup: dialed within the window, skip (mDNS re-announce).
                    let now = tokio::time::Instant::now();
                    if last_dial
                        .get(&id)
                        .is_some_and(|prev| now.duration_since(*prev) < MDNS_REDIAL_WINDOW)
                    {
                        continue;
                    }
                    // Already a fresh contact (identity resolved): no re-sync needed.
                    let already_fresh = {
                        let mut store = node.contacts.lock().await;
                        store
                            .list()
                            .unwrap_or_default()
                            .into_iter()
                            .any(|c| c.endpoint_id == id && c.enc_pubkey.is_some())
                    };
                    if already_fresh {
                        continue;
                    }
                    last_dial.insert(id.clone(), now);

                    let node2 = node.clone();
                    let sem2 = sem.clone();
                    tokio::spawn(async move {
                        let Ok(_permit) = sem2.acquire_owned().await else { return };
                        let Ok(peer) = id.parse() else {
                            warn!(peer = %id, "mDNS bridge: invalid endpoint_id, skipping");
                            return;
                        };
                        match tokio::time::timeout(
                            MAINTENANCE_CONNECT_TIMEOUT,
                            crate::contacts::sync_contacts_with_peer(&node2, peer),
                        )
                        .await
                        {
                            Ok(Ok(changed)) => info!(peer = %id, changed, "mDNS bridge: contact-sync succeeded"),
                            Ok(Err(e)) => warn!(peer = %id, error = %e, "mDNS bridge: contact-sync failed"),
                            Err(_) => warn!(peer = %id, "mDNS bridge: contact-sync timeout"),
                        }
                    });
                }
                DiscoveryEvent::Expired { endpoint_id } => {
                    node.lan_neighbors
                        .lock()
                        .await
                        .remove(&endpoint_id.to_string());
                }
                _ => {}
            }
        }
    });
}

/// Periodic directory discovery interval, deliberately much sparser than maintenance (60s) and heartbeat (1h): it is not
/// refresh of KNOWN contacts (that is `spawn_maintenance`) but a net for finding NEW contacts in the presence pool.
/// Rarely changing need, so 6 hours is responsive enough. Together with the small `DISCOVERY_NEW_BATCH` it honors "do not
/// dial every candidate each tick".
const DIRECTORY_DISCOVERY_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Max NEW presence candidates (not yet in `ContactStore`) dialed per discovery tick. Small on purpose: once one peer of
/// another cluster is known, its directory spreads transitively via contact-sync, and it bounds dial bursts if the pool grows.
const DISCOVERY_NEW_BATCH: usize = 5;

/// Runs PERIODICALLY (loop, every `DIRECTORY_DISCOVERY_INTERVAL`), complementing `spawn_directory_bootstrap` which runs once
/// when `ContactStore` is empty. Without it, a node that already knows SOMEONE never tries presence again, and two clusters
/// sharing a `presence_url` may never meet. Each tick:
/// 1. Skip if `ContactStore` is empty; that is bootstrap's domain.
/// 2. `GET {presence_url}/presence/list`, filter candidates NOT in `ContactStore` and not self.
/// 3. Dial at most `DISCOVERY_NEW_BATCH` new candidates via `sync_bounded`; the rest spread via maintenance/later ticks.
///
/// Domain-blind: presence only bridges to `endpoint_id`; contact data comes purely from sync.
pub(crate) fn spawn_directory_discovery(node: Node) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            tokio::time::sleep(DIRECTORY_DISCOVERY_INTERVAL).await;

            // Known set and whether it is empty, under one lock.
            let (known, is_empty): (std::collections::BTreeSet<String>, bool) = {
                let mut store = node.contacts.lock().await;
                let ids: std::collections::BTreeSet<String> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.endpoint_id != node.self_id)
                    .map(|c| c.endpoint_id)
                    .collect();
                let empty = ids.is_empty();
                (ids, empty)
            };
            if is_empty {
                continue; // empty ContactStore: spawn_directory_bootstrap handles it.
            }

            let cfg = Settings::load(&node.config_path);
            let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) else {
                continue; // presence not configured.
            };

            let new_candidates: Vec<String> =
                match client.get(format!("{url}/presence/list")).send().await {
                    Ok(resp) => resp
                        .json::<serde_json::Value>()
                        .await
                        .ok()
                        .and_then(|v| v.get("candidates").cloned())
                        .and_then(|v| serde_json::from_value::<Vec<PresenceCandidate>>(v).ok())
                        .unwrap_or_default()
                        .into_iter()
                        .map(|c| c.endpoint_id)
                        .filter(|id| id != &node.self_id && !known.contains(id))
                        .take(DISCOVERY_NEW_BATCH)
                        .collect(),
                    Err(e) => {
                        warn!(error = %e, "directory discovery: failed to fetch presence candidates");
                        continue;
                    }
                };

            if new_candidates.is_empty() {
                continue; // no new candidates: every online one is already known.
            }
            info!(
                baru = new_candidates.len(),
                "directory discovery tick: dialing new presence candidates"
            );
            sync_bounded(&node, new_candidates).await;
        }
    });
}

#[cfg(test)]
mod relay_watchdog_tests {
    use super::*;

    #[test]
    fn reset_waits_for_sustained_outage_and_backs_off() {
        let s = Duration::from_secs;
        assert!(!relay_reset_due(s(30), None), "a short outage is left to iroh");
        assert!(relay_reset_due(s(90), None));
        assert!(!relay_reset_due(s(600), Some(s(60))), "no reset storm while the relay stays down");
        assert!(relay_reset_due(s(600), Some(s(300))));
    }
}
