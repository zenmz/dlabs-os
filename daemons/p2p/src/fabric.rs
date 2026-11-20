//! Generic fabric: `TopicMode` subscribe/reader, presence and SSE `/events`; the reader branches only on `TopicMode`.

use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use iroh_gossip::api::{Event as GossipEvt, GossipReceiver};
use rand_core::{OsRng, RngCore};
use serde::Deserialize;
use serde_json::json;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tracing::{debug, info, warn};

use crate::state::{Node, TopicMember, TopicMode};
use crate::util::{b64_decode, b64_encode, bad_request, emit, parse_topic};

/// Idempotent subscribe; a topic keeps one mode for the process lifetime. Returns true if already subscribed.
pub(crate) async fn ensure_subscribed(
    node: &Node,
    topic_hex: &str,
    mode: TopicMode,
    bootstrap: Vec<EndpointId>,
) -> Result<bool> {
    let topic_id = parse_topic(topic_hex).context("topic is not 32-byte hex")?;

    let existing = {
        let t = node.topics.lock().await;
        match t.get(topic_hex) {
            Some((s, m, _)) if *m == mode => Some(s.clone()),
            Some((_, m, _)) => bail!("topic already in use with mode {m:?}, cannot become {mode:?}"),
            None => None,
        }
    };
    // Re-dial bootstrap even when already subscribed: after a restart both sides would otherwise wait for the other to dial.
    if let Some(sender) = existing {
        refresh_existing(node, &sender, topic_hex, mode, &bootstrap).await;
        return Ok(true);
    }

    let (sender, receiver) = node
        .gossip
        .subscribe(topic_id, bootstrap.clone())
        .await
        .context("subscribe gossip")?
        .split();

    let generation = node.topic_gen.fetch_add(1, Ordering::Relaxed);
    let lost_race = {
        let mut t = node.topics.lock().await;
        match t.get(topic_hex) {
            Some((s, m, _)) if *m == mode => Some(s.clone()),
            Some((_, m, _)) => bail!("topic already in use with mode {m:?}, cannot become {mode:?}"),
            None => {
                t.insert(topic_hex.to_string(), (sender, mode, generation));
                None
            }
        }
    };
    // Lost the race: the winner may have subscribed without bootstrap, so still refresh.
    if let Some(winner) = lost_race {
        refresh_existing(node, &winner, topic_hex, mode, &bootstrap).await;
        return Ok(true);
    }

    info!(topic = %topic_hex, mode = %mode.label(), peers = bootstrap.len(), "topic subscribed");
    // Keep the abort handle so `POST /docs/forget` can stop this reader.
    let handle = tokio::spawn(topic_reader(mode, topic_hex.to_string(), receiver, node.clone(), generation));
    {
        // Insert only if no newer generation's handle exists.
        let mut readers = node.topic_readers.lock().await;
        match readers.get(topic_hex) {
            Some((_, g)) if *g > generation => {}
            _ => {
                readers.insert(topic_hex.to_string(), (handle.abort_handle(), generation));
            }
        }
    }
    // Re-check ownership after the gap: `doc_forget` or a fast-dying reader may have left the topic unowned.
    {
        // Owned: proceed. Superseded: a newer same-mode generation already joined. Gone: subscription torn down.
        enum Nasib { Milik, Digantikan, Hilang }
        let nasib = {
            let t = node.topics.lock().await;
            match t.get(topic_hex) {
                Some((_, _, g)) if *g == generation => Nasib::Milik,
                Some((_, m, _)) if *m == mode => Nasib::Digantikan,
                Some(_) => Nasib::Hilang,
                None => Nasib::Hilang,
            }
        };
        if !matches!(nasib, Nasib::Milik) {
            // Remove the handle only if it belongs to this generation.
            {
                let mut readers = node.topic_readers.lock().await;
                if matches!(readers.get(topic_hex), Some((_, g)) if *g == generation) {
                    if let Some((h, _)) = readers.remove(topic_hex) {
                        h.abort();
                    }
                }
            }
            handle.abort();
            if matches!(nasib, Nasib::Digantikan) {
                warn!(topic = %topic_hex, generation, "reader superseded by a newer generation during setup: this reader cancelled, subscription kept");
                return Ok(true);
            }
            warn!(topic = %topic_hex, generation, "subscription removed during reader setup: reader cancelled");
            // `Err`, not `Ok(false)`: the caller must know it did not join.
            bail!("topic subscription torn down during reader setup, try again");
        }
    }
    catch_up_with(node, topic_hex, mode, &bootstrap).await;
    Ok(false)
}

/// Re-dial bootstrap and pull catch-up on an existing subscription.
async fn refresh_existing(
    node: &Node,
    sender: &iroh_gossip::api::GossipSender,
    topic: &str,
    mode: TopicMode,
    bootstrap: &[EndpointId],
) {
    if bootstrap.is_empty() {
        return;
    }
    if let Err(e) = sender.join_peers(bootstrap.to_vec()).await {
        warn!(topic = %topic, error = %e, "join_peers on existing subscription failed");
    } else {
        info!(topic = %topic, peers = bootstrap.len(), "bootstrap re-dialed on existing subscription");
    }
    catch_up_with(node, topic, mode, bootstrap).await;
}

/// Gossip wire frame limit (iroh-gossip default); an oversized write kills the whole connection loop to that neighbour.
/// Not raised: the receiver's `read_lp` limit would break older peers.
pub(crate) const GOSSIP_WIRE_LIMIT: usize = 4096;
/// Leaves room for the postcard envelope.
pub(crate) const GOSSIP_PAYLOAD_LIMIT: usize = GOSSIP_WIRE_LIMIT - 512;

/// Max bootstrap peers pulled per `ensure_subscribed`.
const CATCH_UP_PEER_CAP: usize = 8;
/// Process-wide cap on concurrent catch-up dials.
pub(crate) const CATCH_UP_CONCURRENCY: usize = 8;
/// `sync_with_peer` has no timeout of its own.
const CATCH_UP_TIMEOUT: Duration = Duration::from_secs(15);
/// Shorter than `CATCH_UP_TIMEOUT`: a retry to the same peer already has evidence it is unresponsive.
const RETRY_TIMEOUT: Duration = Duration::from_secs(5);
/// Kept small and taken before `catch_up_slots` so retries cannot starve catch-up.
pub(crate) const RETRY_CONCURRENCY: usize = 2;
/// Minimum gap between `Lagged` resyncs per reader.
const LAGGED_RESYNC_DEBOUNCE_MS: i64 = 30_000;

/// Pull catch-up straight from bootstrap peers without waiting for `NeighborUp`, which may never fire.
async fn catch_up_with(node: &Node, topic: &str, mode: TopicMode, bootstrap: &[EndpointId]) {
    if mode == TopicMode::Ephemeral || bootstrap.is_empty() {
        return;
    }
    remember_topic_members(node, topic, bootstrap.iter().map(|i| i.to_string())).await;
    // Online peers first, the rest shuffled so every contact gets a turn across ticks.
    let online = node.online_peer_ids().await;
    let mut picks: Vec<EndpointId> = bootstrap.to_vec();
    for i in (1..picks.len()).rev() {
        let j = (OsRng.next_u32() as usize) % (i + 1);
        picks.swap(i, j);
    }
    picks.sort_by_key(|id| !online.contains(&id.to_string())); // stable: online first
    picks.truncate(CATCH_UP_PEER_CAP);

    for id in picks {
        let n = node.clone();
        let tp = topic.to_string();
        tokio::spawn(async move {
            // Process-wide dial quota.
            let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                return;
            };
            let fut = async {
                match mode {
                    TopicMode::MergeDoc => crate::merge_sync::sync_with_peer(&n, &tp, id).await,
                    _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                }
            };
            match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                Ok(Ok(_)) => info!(topic = %tp, peer = %id, "proactive catch-up after subscribe"),
                Ok(Err(e)) => warn!(topic = %tp, peer = %id, error = %e, "proactive catch-up failed"),
                Err(_) => warn!(topic = %tp, peer = %id, "proactive catch-up timed out after 15s"),
            }
        });
    }
}

/// Reads gossip events of one topic; on exit it must run `reader_cleanup` or a zombie topic remains.
async fn topic_reader(
    mode: TopicMode,
    topic: String,
    mut rx: GossipReceiver,
    node: Node,
    generation: u64,
) {
    let mut last_resync_ms: i64 = 0;
    while let Some(ev) = rx.next().await {
        match ev {
            Ok(GossipEvt::Received(msg)) => {
                // A received message proves the neighbour is alive, even without `NeighborUp`.
                presence_up(&node, &topic, msg.delivered_from).await;
                // Pokes are handled here and never reach merge/ingest or `/events`.
                if crate::sentinel::is_sentinel(&msg.content) {
                    handle_sentinel(&node, &topic, mode, &msg.content, msg.delivered_from).await;
                    continue;
                }
                match mode {
                    TopicMode::Ephemeral => emit(
                        &node.events,
                        json!({ "type": "topic", "topic": topic, "payload": b64_encode(&msg.content) }),
                    ),
                    TopicMode::MergeDoc => {
                        let tk = node.keys_for_topic(&topic).await;
                        if let Err(e) =
                            crate::doc::merge_and_emit(&node, &topic, &msg.content, &tk).await
                        {
                            warn!(topic = %topic, error = %e, "doc gossip merge failed");
                        }
                    }
                    TopicMode::AppendFeed => {
                        crate::feed::ingest_gossip(&node, &topic, &msg.content).await;
                    }
                }
            }
            Ok(GossipEvt::NeighborUp(id)) => {
                presence_up(&node, &topic, id).await;
                if mode != TopicMode::Ephemeral {
                    // Bounded by timeout and permit like every other dial.
                    let n = node.clone();
                    let tp = topic.clone();
                    tokio::spawn(async move {
                        let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                            return;
                        };
                        let fut = async {
                            match mode {
                                TopicMode::MergeDoc => {
                                    crate::merge_sync::sync_with_peer(&n, &tp, id).await
                                }
                                _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                            }
                        };
                        match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                            Ok(Ok(_)) => {}
                            Ok(Err(e)) => {
                                warn!(topic = %tp, peer = %id, error = %e, "catch-up after NeighborUp failed")
                            }
                            Err(_) => {
                                warn!(topic = %tp, peer = %id, "catch-up after NeighborUp timed out after 15s")
                            }
                        }
                    });
                }
            }
            Ok(GossipEvt::NeighborDown(id)) => presence_down(&node, &topic, id).await,
            // Debounced: resyncing on every `Lagged` would add the load that caused it.
            Ok(GossipEvt::Lagged) => {
                let now = crate::util::now_ms();
                if now - last_resync_ms < LAGGED_RESYNC_DEBOUNCE_MS {
                    warn!(topic = %topic, "gossip lagged: resync skipped (debounce)");
                } else {
                    last_resync_ms = now;
                    warn!(topic = %topic, "gossip lagged: triggering catch-up");
                    resync_topic(&node, &topic, mode, ResyncReason::Lagged).await;
                }
            }
            Err(e) => {
                warn!(topic = %topic, error = %e, "topic reader stopped");
                break;
            }
        }
    }
    reader_cleanup(&node, &topic, generation).await;
}

/// Record peers interested in a topic: app members, inbound ALPN `remote_id()`, and poke writers.
pub(crate) async fn remember_topic_members(
    node: &Node,
    topic: &str,
    peers: impl Iterator<Item = String>,
) {
    remember_topic_members_from(node, topic, peers, MemberSource::App).await;
}

/// Where a membership came from, and so how far it is trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberSource {
    /// Registered by the app or bootstrap: our own knowledge.
    App,
    /// Self-registered peer: a push target, never a basis for dialing third parties.
    Wire,
}

pub(crate) async fn remember_topic_members_from(
    node: &Node,
    topic: &str,
    peers: impl Iterator<Item = String>,
    source: MemberSource,
) {
    let now = crate::util::now_ms();
    let mut m = node.topic_members.lock().await;
    let e = m.entry(topic.to_string()).or_default();
    for id in peers {
        let entri = e.entry(id).or_insert(TopicMember {
            last_seen: now,
            tepercaya: false,
        });
        entri.last_seen = now;
        // Once trusted stays trusted.
        entri.tepercaya |= source == MemberSource::App;
    }
    // Evict untrusted, longest-silent entries first so throwaway identities cannot push out real peers.
    while e.len() > TOPIC_MEMBERS_CAP {
        let korban = e
            .iter()
            .min_by_key(|(_, v)| (v.tepercaya, v.last_seen))
            .map(|(k, _)| k.clone());
        let Some(korban) = korban else { break };
        e.remove(&korban);
    }
}

/// Peers remembered per topic; beyond this the longest-silent is dropped.
const TOPIC_MEMBERS_CAP: usize = 64;

/// Handle a poke: decide whether to pull, then pull from its writer.
/// Dedupe, debounce, jitter and `catch_up_slots` keep N-1 receivers from stampeding one writer.
async fn handle_sentinel(
    node: &Node,
    topic: &str,
    mode: TopicMode,
    content: &[u8],
    delivered_from: EndpointId,
) {
    let smode = match mode {
        TopicMode::MergeDoc => crate::sentinel::SentinelMode::Doc,
        TopicMode::AppendFeed => crate::sentinel::SentinelMode::Feed,
        // Ephemeral has no pull path; the poke stops here instead of reaching `/events`.
        TopicMode::Ephemeral => return,
    };
    let now = crate::util::now_ms();
    let Some(s) = crate::sentinel::parse(content, smode, topic, now) else {
        // Log rejections: clock skew over 60s silently drops every poke from a machine.
        debug!(topic = %topic, "poke rejected (shape/mode/topic/age mismatch)");
        return;
    };
    if s.f == node.self_id {
        return; // our own poke bounced back
    }
    // Pokes are unsigned and `f` picks who we dial, so only known contacts, app-registered members or online neighbours pass (not `MemberSource::Wire`).
    // Keep the three lookups as separate statements: a chained `||` holds `topic_members` while taking `online_peers`, the reverse of `resync_topic` (ABBA deadlock).
    let kontak_dikenal = node.contacts.lock().await.is_known(&s.f);
    let anggota_tepercaya = !kontak_dikenal
        && node
            .topic_members
            .lock()
            .await
            .get(topic)
            .is_some_and(|m| m.get(&s.f).is_some_and(|e| e.tepercaya));
    let tetangga_daring = !kontak_dikenal
        && !anggota_tepercaya
        && node
            .online_peers
            .lock()
            .await
            .get(topic)
            .is_some_and(|p| p.contains(&s.f));
    let dikenal = kontak_dikenal || anggota_tepercaya || tetangga_daring;
    if !dikenal {
        debug!(topic = %topic, from = %s.f, "poke rejected (unknown writer)");
        return;
    }
    let keputusan = node
        .sentinel
        .lock()
        .await
        .decide_pull(topic, &s.f, &s.g, now);
    let tunda = match keputusan {
        crate::sentinel::PullDecision::Sekarang => 0u64,
        // Scheduled, not dropped: with no periodic anti-entropy, the last write before silence would never propagate.
        crate::sentinel::PullDecision::Nanti(ms) => ms,
        crate::sentinel::PullDecision::Lewati => return,
    };
    let Ok(peer) = s.f.parse::<EndpointId>() else {
        return;
    };
    // Record the writer as an untrusted `Wire` member so it becomes a directed-push target; `presence_up` is not called because the writer may not be a direct neighbour.
    remember_topic_members_from(node, topic, std::iter::once(s.f.clone()), MemberSource::Wire).await;

    let n = node.clone();
    let tp = topic.to_string();
    let from = s.f.clone();
    let pengantar = delivered_from.to_string();
    let mut gen = s.g.clone();
    tokio::spawn(async move {
        if tunda > 0 {
            // An empty token bucket means wait again, never cancel: a poke must not be lost.
            let mut sisa = tunda;
            loop {
                tokio::time::sleep(Duration::from_millis(sisa)).await;
                let lanjut = n.sentinel.lock().await.lanjutkan_tertunda(
                    &tp,
                    &from,
                    &gen,
                    crate::util::now_ms(),
                );
                match lanjut {
                    crate::sentinel::LanjutTarik::Mulai(g) => {
                        gen = g;
                        break;
                    }
                    crate::sentinel::LanjutTarik::Tunggu(ms) => sisa = ms,
                }
            }
        }

        let mut percobaan = 0usize;
        // Cap for the whole chain, never reset: otherwise unsigned pokes with fresh generations could make us dial the named peer forever without paying a token.
        const PUTARAN_MAKS: usize = 16;
        let mut putaran = 0usize;
        loop {
            putaran += 1;
            if putaran > PUTARAN_MAKS {
                n.sentinel.lock().await.lepaskan(&tp, &from);
                warn!(topic = %tp, from = %from, round = PUTARAN_MAKS, "poke chain hit the round cap: released");
                break;
            }
            // The final attempt goes to a different peer: retrying a dead writer cannot succeed.
            let sasaran = if percobaan >= crate::sentinel::PERCOBAAN_PEER_LAIN {
                match pilih_peer_lain(&n, &tp, &from, &pengantar).await {
                    Some(p) => p,
                    None => {
                        // `lepaskan`, not `sukses_tarik`: the latter keeps `inflight`, which would lock this pair for the process lifetime.
                        n.sentinel.lock().await.lepaskan(&tp, &from);
                        warn!(topic = %tp, "no other peer for the final poke attempt");
                        break;
                    }
                }
            } else {
                peer
            };

            // Re-randomized per attempt so retries do not run in lockstep.
            let jitter = (OsRng.next_u32() as u64) % crate::sentinel::PULL_JITTER_MS;
            tokio::time::sleep(Duration::from_millis(jitter)).await;

            let hasil = {
                // Own retry quota taken before `catch_up_slots`, so retry chains cannot starve catch-up and resync.
                let _retry = if percobaan > 0 {
                    match n.retry_slots.clone().acquire_owned().await {
                        Ok(p) => Some(p),
                        Err(_) => {
                            n.sentinel.lock().await.lepaskan(&tp, &from);
                            break;
                        }
                    }
                } else {
                    None
                };
                let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                    n.sentinel.lock().await.lepaskan(&tp, &from);
                    break;
                };
                // The first attempt gets 15s for hole-punching; later ones to the same peer are shorter.
                let batas = if percobaan == 0 {
                    CATCH_UP_TIMEOUT
                } else {
                    RETRY_TIMEOUT
                };
                let fut = async {
                    match mode {
                        TopicMode::MergeDoc => {
                            crate::merge_sync::sync_with_peer(&n, &tp, sasaran).await
                        }
                        _ => crate::feed::sync_with_peer(&n, &tp, sasaran).await,
                    }
                };
                tokio::time::timeout(batas, fut).await
            };

            let galat: Option<String> = match hasil {
                Ok(Ok(_)) => None,
                Ok(Err(e)) => Some(e.to_string()),
                Err(_) => Some("timeout".to_string()),
            };

            match galat {
                None => {
                    info!(topic = %tp, peer = %sasaran, percobaan, "payload pulled after sentinel poke");
                    // A generation that arrived during the pull must be run once more.
                    match n.sentinel.lock().await.sukses_tarik(&tp, &from, &gen) {
                        Some(g) => {
                            gen = g;
                            percobaan = 0;
                        }
                        None => break,
                    }
                    tokio::time::sleep(Duration::from_millis(
                        crate::sentinel::PULL_DEBOUNCE_MS as u64,
                    ))
                    .await;
                }
                Some(e) => {
                    warn!(topic = %tp, peer = %sasaran, percobaan, error = %e, "pull after poke failed");
                    let rencana =
                        n.sentinel
                            .lock()
                            .await
                            .gagal_tarik(&tp, &from, &gen, crate::util::now_ms());
                    match rencana {
                        Some(r) => {
                            gen = r.gen;
                            percobaan = r.percobaan;
                            tokio::time::sleep(Duration::from_millis(r.jeda_ms)).await;
                        }
                        None => break,
                    }
                }
            }
        }
    });
}

/// Peers other than the writer to ask for the payload: `delivered_from` first, then online neighbours, then the most recently heard topic members.
async fn pilih_peer_lain(
    node: &Node,
    topic: &str,
    penulis: &str,
    pengantar: &str,
) -> Option<EndpointId> {
    let layak = |id: &str| id != penulis && id != node.self_id && !id.is_empty();

    if layak(pengantar) {
        if let Ok(p) = pengantar.parse::<EndpointId>() {
            return Some(p);
        }
    }
    if let Some(daring) = node.online_peers.lock().await.get(topic) {
        for id in daring.iter() {
            if layak(id) {
                if let Ok(p) = id.parse::<EndpointId>() {
                    return Some(p);
                }
            }
        }
    }
    let anggota = node.topic_members.lock().await;
    let mut kandidat: Vec<_> = anggota
        .get(topic)?
        .iter()
        .filter(|(id, _)| layak(id))
        .collect();
    kandidat.sort_by_key(|(_, v)| std::cmp::Reverse(v.last_seen));
    kandidat
        .into_iter()
        .find_map(|(id, _)| id.parse::<EndpointId>().ok())
}

/// Broadcast a poke for `topic`, called by the writer when the payload is too large for gossip; complements directed push.
pub(crate) async fn broadcast_sentinel(node: &Node, topic: &str, mode: TopicMode, gen: &str) {
    let smode = match mode {
        TopicMode::MergeDoc => crate::sentinel::SentinelMode::Doc,
        TopicMode::AppendFeed => crate::sentinel::SentinelMode::Feed,
        TopicMode::Ephemeral => return,
    };
    let now = crate::util::now_ms();
    match node.sentinel.lock().await.decide_emit(topic, gen, now) {
        crate::sentinel::EmitDecision::Sekarang => {}
        // Braked pokes are scheduled, not dropped.
        crate::sentinel::EmitDecision::Nanti(ms) => {
            let n = node.clone();
            let tp = topic.to_string();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                let Some(gen) = n
                    .sentinel
                    .lock()
                    .await
                    .ambil_utang_siar(&tp, crate::util::now_ms())
                else {
                    return;
                };
                kirim_sentinel(&n, &tp, smode, &gen).await;
            });
            return;
        }
        crate::sentinel::EmitDecision::Lewati => return,
    }
    kirim_sentinel(node, topic, smode, gen).await;
}

/// Broadcast a poke unchanged.
async fn kirim_sentinel(node: &Node, topic: &str, smode: crate::sentinel::SentinelMode, gen: &str) {
    let harus = match smode {
        crate::sentinel::SentinelMode::Doc => TopicMode::MergeDoc,
        crate::sentinel::SentinelMode::Feed => TopicMode::AppendFeed,
    };
    let sender = {
        let t = node.topics.lock().await;
        match t.get(topic) {
            Some((s, m, _)) if *m == harus => Some(s.clone()),
            _ => None,
        }
    };
    let Some(sender) = sender else {
        node.sentinel.lock().await.batalkan_siaran(topic);
        debug!(topic = %topic, "poke not broadcast (topic not subscribed in this mode)");
        return;
    };
    let payload = crate::sentinel::encode(smode, topic, &node.self_id, gen, crate::util::now_ms());
    if let Err(e) = sender.broadcast(payload.into()).await {
        node.sentinel.lock().await.batalkan_siaran(topic);
        warn!(topic = %topic, error = %e, "sentinel poke broadcast failed");
    }
}

/// Why a resync was triggered, so the `warn!` does not mislead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResyncReason {
    Lagged,
    /// Payload exceeds the gossip frame limit: pushed directly over ALPN.
    Dorongan,
}

impl ResyncReason {
    fn label(self) -> &'static str {
        match self {
            ResyncReason::Lagged => "lagged",
            ResyncReason::Dorongan => "dorongan-muatan-kebesaran",
        }
    }
}

/// Re-sync with this topic's neighbours over ALPN instead of gossip.
pub(crate) async fn resync_topic(node: &Node, topic: &str, mode: TopicMode, alasan: ResyncReason) {
    if mode == TopicMode::Ephemeral {
        return; // ephemeral has no catch-up
    }
    // Targets: peers online on this topic plus members the app registered.
    let peers: Vec<EndpointId> = {
        let online = node.online_peers.lock().await;
        let members = node.topic_members.lock().await;
        let daring: Vec<String> = online.get(topic).into_iter().flatten().cloned().collect();
        let mut anggota: Vec<(String, i64)> = members
            .get(topic)
            .into_iter()
            .flatten()
            .filter(|(p, _)| !daring.contains(p))
            .map(|(p, v)| (p.clone(), v.last_seen))
            .collect();
        // Newest first, shuffled among equals, so rarely-seen peers still get a turn.
        anggota.sort_by_key(|(_, seen)| std::cmp::Reverse(*seen));
        let batas_acak = anggota.len().min(16);
        for i in (1..batas_acak).rev() {
            let j = (OsRng.next_u32() as usize) % (i + 1);
            anggota.swap(i, j);
        }
        // Live gossip neighbours go first but may not take the whole quota.
        let jatah_daring = CATCH_UP_PEER_CAP.saturating_sub(3).min(daring.len());
        daring
            .into_iter()
            .take(jatah_daring)
            .chain(anggota.into_iter().map(|(p, _)| p))
            .filter_map(|p| p.parse().ok())
            .take(CATCH_UP_PEER_CAP)
            .collect()
    };
    for id in peers {
        let n = node.clone();
        let tp = topic.to_string();
        tokio::spawn(async move {
            // Same process-wide dial quota as catch-up, not a second semaphore.
            let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                return;
            };
            let fut = async {
                match mode {
                    TopicMode::MergeDoc => crate::merge_sync::sync_with_peer(&n, &tp, id).await,
                    _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                }
            };
            // Timeout: a peer that answers then stalls would hang this task forever.
            match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    warn!(topic = %tp, peer = %id, reason = alasan.label(), error = %e, "resync failed")
                }
                Err(_) => {
                    warn!(topic = %tp, peer = %id, reason = alasan.label(), "resync timed out after 15s")
                }
            }
        });
    }
}

/// Reader dead means subscription dead: remove the `node.topics` entry so a zombie topic is not reported as subscribed.
async fn reader_cleanup(node: &Node, topic: &str, generation: u64) {
    {
        // Remove only if the entry still belongs to this reader's generation.
        let mut t = node.topics.lock().await;
        match t.get(topic) {
            Some((_, _, g)) if *g == generation => {
                t.remove(topic);
                let mut readers = node.topic_readers.lock().await;
                if matches!(readers.get(topic), Some((_, g)) if *g == generation) {
                    readers.remove(topic);
                }
            }
            _ => {
                warn!(topic = %topic, generation, "old reader stopped, subscription already superseded: not removed");
                return;
            }
        }
    }
    let dropped = node
        .online_peers
        .lock()
        .await
        .remove(topic)
        .unwrap_or_default();
    for peer in dropped {
        if !node.peer_online_elsewhere(topic, &peer).await {
            emit(
                &node.events,
                json!({ "type": "presence", "topic": topic, "peer": peer, "online": false }),
            );
        }
    }
    warn!(topic = %topic, "topic subscription released (reader stopped)");
}

/// Mark a peer as a live neighbour on `topic`. Idempotent: SSE `presence` is emitted only on status change.
pub(crate) async fn presence_up(node: &Node, topic: &str, id: EndpointId) {
    // The liveness stamp is recorded every time, even when the entry exists.
    node.presence_seen
        .lock()
        .await
        .insert(id.to_string(), crate::util::now_ms());
    // Persistent proof of life (`presence_seen` is in-memory only); called outside the `online_peers` guard.
    crate::liveness::mark_alive(node, &id.to_string()).await;
    let baru = node
        .online_peers
        .lock()
        .await
        .entry(topic.to_string())
        .or_default()
        .insert(id.to_string());
    if !baru {
        return;
    }
    emit(
        &node.events,
        json!({ "type": "presence", "topic": topic, "peer": id.to_string(), "online": true }),
    );
}

pub(crate) async fn presence_down(node: &Node, topic: &str, id: EndpointId) {
    {
        let mut map = node.online_peers.lock().await;
        if let Some(peers) = map.get_mut(topic) {
            peers.remove(&id.to_string());
            if peers.is_empty() {
                map.remove(topic);
            }
        }
    }
    emit(
        &node.events,
        json!({ "type": "presence", "topic": topic, "peer": id.to_string(), "online": false }),
    );
}

/// `true` if `topic` is subscribed with `mode` (anti-spoof sync gating).
pub(crate) async fn subscribed_as(node: &Node, topic: &str, mode: TopicMode) -> bool {
    matches!(node.topics.lock().await.get(topic), Some((_, m, _)) if *m == mode)
}


pub(crate) async fn events_sse(
    State(node): State<Node>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = node.events.subscribe();
    // Snapshot on connect: send an `identity` frame first so new or reconnecting subscribers get it.
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    let snapshot = json!({ "type": "identity", "endpoint_id": node.self_id, "nickname": nickname });
    let head = tokio_stream::once(Ok::<Event, Infallible>(
        Event::default().data(snapshot.to_string()),
    ));
    let dropped = node.events_dropped.clone();
    let tail = BroadcastStream::new(rx)
        .map(move |msg| Ok(Event::default().data(frame_data(msg, &dropped))));
    Sse::new(head.chain(tail)).keep_alive(KeepAlive::default())
}

/// Convert one broadcast `recv()` result into SSE frame content; split out so the `Lagged` arm is testable.
fn frame_data(msg: Result<String, BroadcastStreamRecvError>, dropped: &AtomicU64) -> String {
    match msg {
        Ok(data) => data,
        // Subscriber fell behind the bus (capacity 512) and events were lost, so report it.
        Err(BroadcastStreamRecvError::Lagged(n)) => {
            dropped.fetch_add(n, Ordering::Relaxed);
            warn!(dropped = n, "/events subscriber lagged: events dropped");
            json!({ "type": "lagged", "dropped": n }).to_string()
        }
    }
}

#[cfg(test)]
mod sse_tests {
    use super::*;
    use tokio::sync::broadcast;

    /// A lagging bus must be reported to the subscriber.
    #[tokio::test]
    async fn pelanggan_tertinggal_dapat_frame_lagged_dan_ikut_terhitung() {
        let (tx, rx) = broadcast::channel::<String>(4);
        let mut stream = BroadcastStream::new(rx);
        for i in 0..10 {
            tx.send(format!("{{\"type\":\"change\",\"i\":{i}}}")).unwrap();
        }
        let dropped = AtomicU64::new(0);

        let pertama = frame_data(stream.next().await.expect("item expected"), &dropped);
        let v: serde_json::Value = serde_json::from_str(&pertama).expect("json");
        assert_eq!(v["type"], "lagged");
        assert_eq!(v["dropped"], 6, "10 dikirim, kapasitas 4 → 6 terbuang");
        assert_eq!(dropped.load(Ordering::Relaxed), 6, "counter must increase");

        let kedua = frame_data(stream.next().await.expect("stream must stay alive"), &dropped);
        assert!(kedua.contains("\"type\":\"change\""));
        assert_eq!(dropped.load(Ordering::Relaxed), 6, "normal event must not increase counter");
    }

    #[tokio::test]
    async fn jalur_normal_meneruskan_apa_adanya() {
        let (tx, rx) = broadcast::channel::<String>(8);
        let mut stream = BroadcastStream::new(rx);
        tx.send("{\"type\":\"presence\"}".to_string()).unwrap();
        let dropped = AtomicU64::new(0);
        let f = frame_data(stream.next().await.expect("item expected"), &dropped);
        assert_eq!(f, "{\"type\":\"presence\"}");
        assert_eq!(dropped.load(Ordering::Relaxed), 0);
    }
}

/// `GET /topics` — live gossip subscriptions in this process plus their neighbours.
pub(crate) async fn topics_list(State(node): State<Node>) -> impl IntoResponse {
    let modes: Vec<(String, TopicMode)> = {
        let t = node.topics.lock().await;
        t.iter().map(|(k, (_, m, _))| (k.clone(), *m)).collect()
    };
    let online = node.online_peers.lock().await;
    let mut topics: Vec<_> = modes
        .into_iter()
        .map(|(topic, mode)| {
            let mut peers: Vec<String> = online
                .get(&topic)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            peers.sort();
            json!({
                "topic": topic,
                "mode": mode.label(),
                // `neighbors` is kept for old readers; `neighbors_presence` is the accurate name.
                "neighbors": peers.len(),
                "neighbors_presence": peers.len(),
                "source": "presence-bookkeeping",
                "peers": peers,
            })
        })
        .collect();
    topics.sort_by(|a, b| a["topic"].as_str().cmp(&b["topic"].as_str()));
    Json(json!({ "topics": topics }))
}

#[derive(Deserialize)]
pub(crate) struct SubscribeReq {
    topic: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    members: Vec<String>,
}

/// `POST /topics/subscribe` — generic ephemeral pubsub (`mode` optional, defaults to ephemeral).
pub(crate) async fn topics_subscribe(
    State(node): State<Node>,
    Json(req): Json<SubscribeReq>,
) -> impl IntoResponse {
    let mode = match req.mode.as_str() {
        "" | "ephemeral" => TopicMode::Ephemeral,
        "merge_doc" => TopicMode::MergeDoc,
        "append_feed" => TopicMode::AppendFeed,
        other => return bad_request(&format!("unknown mode: {other}")),
    };
    let bootstrap: Vec<EndpointId> = req.members.iter().filter_map(|m| m.parse().ok()).collect();
    match ensure_subscribed(&node, &req.topic, mode, bootstrap).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct PublishReq {
    topic: String,
    /// Opaque bytes, base64.
    payload: String,
}

/// `POST /topics/publish` — broadcast opaque bytes to a subscribed ephemeral topic.
pub(crate) async fn topics_publish(
    State(node): State<Node>,
    Json(req): Json<PublishReq>,
) -> impl IntoResponse {
    let Some(bytes) = b64_decode(&req.payload) else {
        return bad_request("payload is not valid base64");
    };
    // Ephemeral has no catch-up, so oversized payloads are rejected (see `GOSSIP_WIRE_LIMIT`).
    if bytes.len() >= GOSSIP_PAYLOAD_LIMIT {
        return bad_request(&format!(
            "payload of {} bytes exceeds the {}-byte gossip frame limit; ephemeral topics have \
             no fallback path, use doc/feed for payloads this large",
            bytes.len(),
            GOSSIP_PAYLOAD_LIMIT
        ));
    }
    // Apps must not forge pokes: receivers use them to decide whom to dial, and sentinels are unsigned.
    if crate::sentinel::is_sentinel(&bytes) {
        return bad_request("payload uses the kernel-internal sentinel marker, which is not allowed");
    }
    let sender = {
        let topics = node.topics.lock().await;
        match topics.get(&req.topic) {
            Some((s, TopicMode::Ephemeral, _)) => s.clone(),
            Some((_, m, _)) => return bad_request(&format!("topic has mode {m:?}, not ephemeral")),
            None => return bad_request("topic is not subscribed"),
        }
    };
    if let Err(e) = sender.broadcast(Bytes::from(bytes)).await {
        return bad_request(&format!("broadcast failed: {e}"));
    }
    info!(topic = %req.topic, "topic publish ok");
    Json(json!({ "ok": true })).into_response()
}
