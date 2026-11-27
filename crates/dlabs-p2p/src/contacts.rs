//! Contact directory: CRDT over `DocStore` (key `contact:{id}:{field}`) synced to any peer via
//! `CONTACT_SYNC_ALPN`; holds endpoint_id, name and X25519 `enc_pubkey` per peer. Domain-blind.

use std::path::Path;

use anyhow::{Context, Result};
use axum::{
    extract::{Path as AxPath, State},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::warn;

use crate::doc::DocStore;
use crate::state::Node;
use crate::util::{bad_request, emit, now_ms, verify_ed25519};

// /1 = incremental Automerge sync (digest-first delta, length-prefixed rounds); /0 was wire-incompatible full snapshots.
pub(crate) const CONTACT_SYNC_ALPN: &[u8] = b"dlabsos/p2p/contact-sync/1";
const MAX_CONTACT_SNAPSHOT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Contact {
    pub(crate) endpoint_id: String,
    pub(crate) nickname: Option<String>,
    pub(crate) enc_pubkey: Option<String>,
    /// Owner's ed25519 signature over their own `enc_pubkey` (hex); binds the key to the endpoint_id against CRDT overwrites.
    pub(crate) enc_pubkey_sig: Option<String>,
    pub(crate) updated_at: i64,
}

/// Contact directory over a flat-scalar `DocStore` (`contact:{id}:{field}` → string).
pub(crate) struct ContactStore {
    inner: DocStore,
    own: Option<OwnEntry>,
}

/// Self entry held in memory since boot, re-applied if CRDT sync from a peer deletes or overwrites it.
struct OwnEntry {
    id: String,
    enc_pubkey: String,
    enc_pubkey_sig: String,
    nickname: Option<String>,
}

impl ContactStore {
    pub(crate) fn load_or_create(path: &Path) -> Result<Self> {
        let mut inner = DocStore::load_or_create(path)?;
        // The file must exist from boot; `DocStore::load_or_create` writes nothing.
        inner.save()?;
        Ok(Self { inner, own: None })
    }

    fn set(&mut self, id: &str, field: &str, value: &str, ts: i64) -> Result<()> {
        self.inner.put(&format!("contact:{id}:{field}"), value)?;
        self.inner
            .put(&format!("contact:{id}:updated_at"), &ts.to_string())?;
        Ok(())
    }

    /// Ensures the contact entry exists; the real name arrives later via `upsert_nickname`.
    pub(crate) fn upsert(&mut self, id: &str, ts: i64) -> Result<()> {
        self.inner
            .put(&format!("contact:{id}:updated_at"), &ts.to_string())?;
        if self.is_own(id) {
            self.ensure_own()?;
        }
        Ok(())
    }

    pub(crate) fn upsert_nickname(&mut self, id: &str, name: &str, ts: i64) -> Result<()> {
        if let Some(own) = self.own.as_mut().filter(|o| o.id == id) {
            own.nickname = Some(name.to_string());
        }
        self.set(id, "nickname", name, ts)
    }

    /// Writes own enc_pubkey and its signature (`sig` = `identity.sign(pubkey_hex.bytes)`, computed by the caller).
    pub(crate) fn upsert_self_enc_pubkey(
        &mut self,
        id: &str,
        pubkey: &str,
        sig: &str,
        ts: i64,
    ) -> Result<()> {
        self.set(id, "enc_pubkey", pubkey, ts)?;
        self.set(id, "enc_pubkey_sig", sig, ts)?;
        self.own = Some(OwnEntry {
            id: id.to_string(),
            enc_pubkey: pubkey.to_string(),
            enc_pubkey_sig: sig.to_string(),
            nickname: self.nickname_of(id),
        });
        Ok(())
    }

    fn is_own(&self, id: &str) -> bool {
        self.own.as_ref().is_some_and(|o| o.id == id)
    }

    /// Re-applies the self entry: `enc_pubkey`/sig always, nickname and `updated_at` only if missing (keeps LWW convergent); `true` if anything was written.
    pub(crate) fn ensure_own(&mut self) -> Result<bool> {
        let Some(own) = self.own.as_ref() else {
            return Ok(false);
        };
        let id = own.id.clone();
        let strict = [
            ("enc_pubkey", own.enc_pubkey.clone()),
            ("enc_pubkey_sig", own.enc_pubkey_sig.clone()),
        ];
        let nickname = own.nickname.clone();
        let mut wrote = false;
        for (field, value) in strict {
            let key = format!("contact:{id}:{field}");
            match self.inner.get(&key)? {
                Some(have) if have == value => continue,
                Some(_) => warn!(field, "self contact entry overwritten by a peer; re-applied"),
                None => {}
            }
            self.inner.put(&key, &value)?;
            wrote = true;
        }
        if let Some(name) = nickname {
            let key = format!("contact:{id}:nickname");
            if self.inner.get(&key)?.is_none_or(|n| n.is_empty()) {
                self.inner.put(&key, &name)?;
                wrote = true;
            }
        }
        let stamp = format!("contact:{id}:updated_at");
        if wrote || self.inner.get(&stamp)?.is_none() {
            self.inner.put(&stamp, &now_ms().to_string())?;
            wrote = true;
        }
        Ok(wrote)
    }

    pub(crate) fn remove(&mut self, id: &str) -> Result<()> {
        anyhow::ensure!(!self.is_own(id), "own contact cannot be deleted");
        for field in ["nickname", "enc_pubkey", "enc_pubkey_sig", "updated_at"] {
            let _ = self.inner.delete(&format!("contact:{id}:{field}"));
        }
        Ok(())
    }

    /// Removes multiple contacts in one pass; skips `self` and returns the IDs actually removed.
    pub(crate) fn remove_many(&mut self, ids: &[String]) -> Vec<String> {
        let mut removed = Vec::new();
        for id in ids {
            if self.is_own(id) {
                continue;
            }
            if self.remove(id).is_ok() {
                removed.push(id.clone());
            }
        }
        removed
    }

    pub(crate) fn list(&mut self) -> Result<Vec<Contact>> {
        use std::collections::BTreeMap;
        let mut acc: BTreeMap<String, Contact> = BTreeMap::new();
        for (key, value) in self.inner.entries()? {
            let mut parts = key.splitn(3, ':');
            if parts.next() != Some("contact") {
                continue;
            }
            let Some(id) = parts.next() else { continue };
            let Some(field) = parts.next() else { continue };
            let c = acc.entry(id.to_string()).or_default();
            c.endpoint_id = id.to_string();
            match field {
                "nickname" => c.nickname = Some(value),
                "enc_pubkey" => c.enc_pubkey = Some(value),
                "enc_pubkey_sig" => c.enc_pubkey_sig = Some(value),
                "updated_at" => c.updated_at = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        Ok(acc.into_values().collect())
    }

    pub(crate) fn is_known(&mut self, id: &str) -> bool {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .any(|c| c.endpoint_id == id)
    }

    /// Stored nickname for `id` (empty → `None`).
    pub(crate) fn nickname_of(&mut self, id: &str) -> Option<String> {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.endpoint_id == id)
            .and_then(|c| c.nickname)
            .filter(|s| !s.is_empty())
    }

    /// Peer enc_pubkey, ONLY if the owner's signature is valid; unsigned or forged keys → `None` (fail-closed).
    pub(crate) fn enc_pubkey_of(&mut self, id: &str) -> Option<String> {
        let c = self
            .list()
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.endpoint_id == id)?;
        let pubkey = c.enc_pubkey.filter(|s| !s.is_empty())?;
        let sig = c.enc_pubkey_sig.filter(|s| !s.is_empty())?;
        verify_ed25519(id, &sig, pubkey.as_bytes()).then_some(pubkey)
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        self.inner.save()
    }

    /// Incremental (digest-first) sync, forwarded to DocStore.
    pub(crate) fn sync_generate(&mut self, st: &mut automerge::sync::State) -> Option<Vec<u8>> {
        self.inner.sync_generate(st)
    }

    pub(crate) fn sync_receive(
        &mut self,
        st: &mut automerge::sync::State,
        bytes: &[u8],
        reasserted: &mut bool,
    ) -> Result<bool> {
        let applied = self.inner.sync_receive(st, bytes)?;
        // Once per sync session: leftover self-entry disputes are settled by the maintenance tick, not 64 ping-pong rounds.
        if applied && !*reasserted && self.ensure_own()? {
            *reasserted = true;
        }
        Ok(applied)
    }
}


/// Contact visibility context built once per request and shared by `list_contacts` and `search_contacts`; each lock is cloned then released (`liveness` is a leaf lock).
struct Visibility {
    now: i64,
    policy: crate::liveness::LivenessPolicy,
    self_id: String,
    pinned: std::collections::HashSet<String>,
    online: std::collections::HashSet<String>,
    liveness: std::collections::BTreeMap<String, crate::liveness::LivenessEntry>,
}

impl Visibility {
    async fn build(node: &Node) -> Self {
        let pinned = node.pins.lock().await.list().into_iter().collect();
        let online = node.online_peer_ids().await.into_iter().collect();
        let liveness = node.liveness.lock().await.snapshot();
        Self {
            now: now_ms(),
            policy: node.liveness_policy,
            self_id: node.self_id.clone(),
            pinned,
            online,
            liveness,
        }
    }

    /// Read-time ghost verdict (non-destructive): hides contacts proven dead; self, pinned and online always show.
    /// Trusted contacts (often auto-set via LAN mDNS) are NOT exempt so dead test nodes still hide after TTL.
    /// Ignores `hide_enabled` so the kill switch keeps the `stale` diagnostic; do not OR in `updated_at` (content change time, not last-seen).
    fn stale(&self, id: &str, _trusted: bool) -> bool {
        if id == self.self_id || self.pinned.contains(id) || self.online.contains(id) {
            return false;
        }
        crate::liveness::is_stale(self.liveness.get(id), self.now, self.policy)
    }

    /// Applies the verdict; the kill switch acts here.
    fn hidden(&self, id: &str, trusted: bool) -> bool {
        self.policy.hide_enabled && self.stale(id, trusted)
    }

    fn entry(&self, id: &str) -> crate::liveness::LivenessEntry {
        self.liveness.get(id).copied().unwrap_or_default()
    }
}

#[derive(Deserialize)]
pub(crate) struct ListContactsQuery {
    /// `1` → only flag `"stale": true` instead of hiding; for diagnosis.
    #[serde(default)]
    include_stale: Option<String>,
}

fn wants_stale(v: &Option<String>) -> bool {
    matches!(v.as_deref(), Some("1") | Some("true") | Some("yes"))
}

pub(crate) async fn list_contacts(
    State(node): State<Node>,
    axum::extract::Query(params): axum::extract::Query<ListContactsQuery>,
) -> impl IntoResponse {
    let list = {
        let mut store = node.contacts.lock().await;
        match store.list() {
            Ok(list) => list,
            Err(e) => return bad_request(&e.to_string()),
        }
    };
    let vis = Visibility::build(&node).await;
    let include_stale = wants_stale(&params.include_stale);
    let trust = node.trust.lock().await;
    let local_names = node.local_names.lock().await;
    let out: Vec<_> = list
        .into_iter()
        .filter_map(|c| {
            let trusted = trust.is_trusted(&c.endpoint_id);
            let stale = vis.stale(&c.endpoint_id, trusted);
            if vis.hidden(&c.endpoint_id, trusted) && !include_stale {
                return None;
            }
            let lv = vis.entry(&c.endpoint_id);
            Some(json!({
                "endpoint_id": c.endpoint_id,
                "nickname": c.nickname,
                // Merge from the LOCAL store (not CRDT), like `trusted` in trust.rs.
                "local_name": local_names.get(&c.endpoint_id),
                "enc_pubkey": c.enc_pubkey,
                "trusted": trusted,
                "updated_at": c.updated_at,
                // Transport fact ("peer answered QUIC at t"), not domain semantics.
                "last_ok": lv.last_ok_ms,
                "first_seen": lv.first_seen_ms,
                "fail_streak": lv.fail_streak,
                "stale": stale,
            }))
        })
        .collect();
    Json(json!({ "contacts": out })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct SearchContactsQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    include_stale: Option<String>,
}

const SEARCH_LIMIT_DEFAULT: usize = 20;
const SEARCH_LIMIT_MAX: usize = 100;

/// Directory search (case-insensitive on nickname, local name, endpoint_id) with the `list_contacts` visibility rule; `limit` is clamped to 1..=100.
pub(crate) async fn search_contacts_internal(
    node: &Node,
    query: &str,
    limit: usize,
    include_stale: bool,
) -> anyhow::Result<Vec<serde_json::Value>> {
    let q = query.trim().to_lowercase();
    let limit = limit.clamp(1, SEARCH_LIMIT_MAX);
    let list = node.contacts.lock().await.list()?;
    let vis = Visibility::build(node).await;
    let trust = node.trust.lock().await;
    let local_names = node.local_names.lock().await;
    Ok(list
        .into_iter()
        .filter(|c| {
            q.is_empty()
                || c.nickname
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&q))
                || local_names
                    .get(&c.endpoint_id)
                    .is_some_and(|n| n.to_lowercase().contains(&q))
                || c.endpoint_id.to_lowercase().contains(&q)
        })
        .filter_map(|c| {
            let trusted = trust.is_trusted(&c.endpoint_id);
            let stale = vis.stale(&c.endpoint_id, trusted);
            if vis.hidden(&c.endpoint_id, trusted) && !include_stale {
                return None;
            }
            Some(json!({
                "endpoint_id": c.endpoint_id,
                "nickname": c.nickname,
                "trusted": trusted,
                "stale": stale,
            }))
        })
        .take(limit)
        .collect())
}

/// Searches the (possibly large) contact directory server-side.
pub(crate) async fn search_contacts(
    State(node): State<Node>,
    axum::extract::Query(params): axum::extract::Query<SearchContactsQuery>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(SEARCH_LIMIT_DEFAULT);
    match search_contacts_internal(&node, &params.q, limit, wants_stale(&params.include_stale)).await {
        Ok(out) => Json(json!({ "contacts": out })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct UpsertContactReq {
    endpoint_id: String,
    #[serde(default)]
    trusted: bool,
    #[serde(default)]
    qr_nonce: Option<String>,
}

/// Upsert that only grants `trusted` on physical proof: the peer is an mDNS neighbor or `qr_nonce` verifies over P2P.
pub(crate) async fn contact_upsert_verified_internal(
    node: &Node,
    endpoint_id: &str,
    trusted: bool,
    qr_nonce: Option<&str>,
) -> anyhow::Result<()> {
    if crate::util::decode_hex32(endpoint_id).is_none() {
        anyhow::bail!("endpoint_id is not valid 32-byte hex");
    }
    if trusted {
        let via_mdns = node.lan_neighbors.lock().await.contains_key(endpoint_id);
        let via_qr = match (qr_nonce, endpoint_id.parse()) {
            (Some(nonce), Ok(peer)) => crate::trust::verify_qr_nonce(node, peer, nonce).await,
            _ => false,
        };
        if !via_mdns && !via_qr {
            anyhow::bail!("trusted may only come from an mDNS neighbor or a verified QR");
        }
    }
    contact_upsert_internal(node, endpoint_id, trusted).await
}

pub(crate) async fn upsert_contact(
    State(node): State<Node>,
    Json(req): Json<UpsertContactReq>,
) -> impl IntoResponse {
    match contact_upsert_verified_internal(&node, &req.endpoint_id, req.trusted, req.qr_nonce.as_deref())
        .await
    {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

pub(crate) async fn contact_upsert_internal(node: &Node, endpoint_id: &str, trusted: bool) -> anyhow::Result<()> {
    if crate::util::decode_hex32(endpoint_id).is_none() {
        anyhow::bail!("endpoint_id is not valid 32-byte hex");
    }
    let ts = now_ms();
    {
        let mut store = node.contacts.lock().await;
        store.upsert(endpoint_id, ts)?;
        store.save()?;
    }
    if trusted {
        node.trust.lock().await.set(endpoint_id, true)?;
    }
    if let Some(peer) = endpoint_id.parse::<iroh::EndpointId>().ok().filter(|_| endpoint_id != node.self_id) {
        let n = node.clone();
        tokio::spawn(async move {
            let _ = sync_contacts_with_peer(&n, peer).await;
        });
    }
    Ok(())
}

pub(crate) async fn list_contacts_internal(node: &Node, include_stale: bool) -> anyhow::Result<Vec<serde_json::Value>> {
    let list = {
        let mut store = node.contacts.lock().await;
        store.list()?
    };
    let vis = Visibility::build(node).await;
    let trust = node.trust.lock().await;
    let local_names = node.local_names.lock().await;
    let out: Vec<_> = list
        .into_iter()
        .filter_map(|c| {
            let trusted = trust.is_trusted(&c.endpoint_id);
            let stale = vis.stale(&c.endpoint_id, trusted);
            if vis.hidden(&c.endpoint_id, trusted) && !include_stale {
                return None;
            }
            let lv = vis.entry(&c.endpoint_id);
            Some(serde_json::json!({
                "endpoint_id": c.endpoint_id,
                "nickname": c.nickname,
                "local_name": local_names.get(&c.endpoint_id),
                "enc_pubkey": c.enc_pubkey,
                "trusted": trusted,
                "updated_at": c.updated_at,
                "last_ok": lv.last_ok_ms,
                "first_seen": lv.first_seen_ms,
                "fail_streak": lv.fail_streak,
                "stale": stale,
            }))
        })
        .collect();
    Ok(out)
}

pub(crate) async fn remove_contact(
    State(node): State<Node>,
    AxPath(endpoint_id): AxPath<String>,
) -> impl IntoResponse {
    // Release the `contacts` guard before touching other local stores: `liveness` is a hot leaf lock and `flush()` blocks on disk (ABBA deadlock risk).
    let hasil = {
        let mut store = node.contacts.lock().await;
        store.remove(&endpoint_id).and_then(|_| store.save())
    };
    match hasil {
        Ok(()) => {
            let _ = node.trust.lock().await.set(&endpoint_id, false);
            let _ = node.local_names.lock().await.set(&endpoint_id, None);
            {
                let mut lv = node.liveness.lock().await;
                lv.forget(&endpoint_id);
                let _ = lv.flush();
            }
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct SetLocalNameReq {
    local_name: String,
}

/// Sets/clears a local name override in the PRIVATE local store (local_names.rs), not the CRDT; empty string clears it.
pub(crate) async fn set_local_name(
    State(node): State<Node>,
    AxPath(endpoint_id): AxPath<String>,
    Json(req): Json<SetLocalNameReq>,
) -> impl IntoResponse {
    let mut store = node.local_names.lock().await;
    match store.set(&endpoint_id, Some(req.local_name.as_str())) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}


/// Anti-loop cap on sync rounds if a peer never signals "done".
const SYNC_MAX_ROUNDS: usize = 64;

/// Responder per-read timeout, against slow-loris peers.
const SYNC_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// Writes one length-prefixed frame (u32 BE + bytes); empty `data` = "nothing more to send".
async fn write_sync_frame(send: &mut iroh::endpoint::SendStream, data: &[u8]) -> Result<()> {
    send.write_all(&(data.len() as u32).to_be_bytes()).await?;
    if !data.is_empty() {
        send.write_all(data).await?;
    }
    Ok(())
}

/// Reads one length-prefixed frame; empty = peer done; frames over `max` are rejected.
async fn read_sync_frame(recv: &mut iroh::endpoint::RecvStream, max: usize) -> Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf)
        .await
        .context("read sync frame length")?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > max {
        anyhow::bail!("sync frame too large: {len}");
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf)
        .await
        .context("read sync frame body")?;
    Ok(buf)
}

/// Two-way contact sync with `peer` via incremental Automerge sync (initiator side); returns 1 if the local store changed, else 0.
pub(crate) async fn sync_contacts_with_peer(node: &Node, peer: iroh::EndpointId) -> Result<usize> {
    let conn = node
        .endpoint
        .connect(peer, CONTACT_SYNC_ALPN)
        .await
        .context("connect contact-sync")?;
    let (mut send, mut recv) = conn.open_bi().await.context("open_bi contact-sync")?;

    let mut st = automerge::sync::State::new();
    let mut changed = false;
    let mut peer_done = false;
    let mut reasserted = false;

    for _ in 0..SYNC_MAX_ROUNDS {
        // Short lock for generate; must not span network awaits.
        let msg = { node.contacts.lock().await.sync_generate(&mut st) };
        let local_done = msg.is_none();
        if write_sync_frame(&mut send, &msg.unwrap_or_default())
            .await
            .is_err()
        {
            break;
        }
        if local_done && peer_done {
            break;
        }
        let reply = match read_sync_frame(&mut recv, MAX_CONTACT_SNAPSHOT).await {
            Ok(r) => r,
            Err(_) => break,
        };
        peer_done = reply.is_empty();
        if !reply.is_empty() {
            let res = {
                let mut store = node.contacts.lock().await;
                store.sync_receive(&mut st, &reply, &mut reasserted)
            };
            match res {
                Ok(applied) => changed |= applied,
                Err(_) => break,
            }
        }
        if local_done && peer_done {
            break;
        }
    }
    let _ = send.finish();

    if changed {
        node.contacts.lock().await.save()?;
        // Reactive FE: directory changed on our side.
        emit(&node.events, json!({ "type": "contacts" }));
    }
    Ok(usize::from(changed))
}

#[derive(Clone)]
pub(crate) struct ContactSyncProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for ContactSyncProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContactSyncProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for ContactSyncProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        // Inbound proof of life: the authenticated QUIC channel proves the peer is alive even when we cannot dial it (symmetric NAT).
        crate::liveness::mark_alive(&self.node, &conn.remote_id().to_string()).await;
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            // Responder side: read first, then reply (mirrors the initiator, which always sends first).
            let mut st = automerge::sync::State::new();
            let mut changed = false;
            let mut reasserted = false;
            for _ in 0..SYNC_MAX_ROUNDS {
                // Per-read timeout (slow-loris); the initiator is covered by the caller.
                let incoming = match tokio::time::timeout(
                    SYNC_READ_TIMEOUT,
                    read_sync_frame(&mut recv, MAX_CONTACT_SNAPSHOT),
                )
                .await
                {
                    Ok(Ok(f)) => f,
                    _ => break, // timeout ATAU error baca
                };
                // peer_done is per iteration; the break is checked at the end of the same iteration.
                let peer_done = incoming.is_empty();
                if !incoming.is_empty() {
                    // Same as the initiator: apply error = break, do not spin up to 64 rounds on corrupt input.
                    let res = {
                        let mut store = self.node.contacts.lock().await;
                        store.sync_receive(&mut st, &incoming, &mut reasserted)
                    };
                    match res {
                        Ok(applied) => changed |= applied,
                        Err(_) => break,
                    }
                }
                let msg = { self.node.contacts.lock().await.sync_generate(&mut st) };
                let local_done = msg.is_none();
                if write_sync_frame(&mut send, &msg.unwrap_or_default())
                    .await
                    .is_err()
                {
                    break;
                }
                if local_done && peer_done {
                    break;
                }
            }
            let _ = send.finish();
            if changed {
                let _ = self.node.contacts.lock().await.save();
                // Reactive FE: a peer's directory update was merged.
                emit(&self.node.events, json!({ "type": "contacts" }));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "p2pd-contacts-{name}-{}.automerge",
            std::process::id()
        ))
    }

    #[test]
    fn enc_pubkey_of_requires_valid_owner_signature() {
        let path = tmp("encbind");
        let mut store = ContactStore::load_or_create(&path).unwrap();
        let id_key = iroh::SecretKey::generate();
        let id = id_key.public().to_string();
        let enc = "ab".repeat(32); // 64 hex = 32 byte X25519 pubkey (dummy)
        let sig = crate::util::to_hex(&id_key.sign(enc.as_bytes()).to_bytes());

        // Signed by the owner → accepted.
        store
            .upsert_self_enc_pubkey(&id, &enc, &sig, now_ms())
            .unwrap();
        assert_eq!(store.enc_pubkey_of(&id), Some(enc.clone()));

        // Poisoning: a peer overwrites enc_pubkey via merge without a valid sig → rejected.
        store.set(&id, "enc_pubkey", &"cd".repeat(32), now_ms()).unwrap();
        assert_eq!(
            store.enc_pubkey_of(&id),
            None,
            "enc_pubkey without a valid owner signature must be rejected (anti-MITM)"
        );
        std::fs::remove_file(&path).ok();
    }

    /// In-memory sync driver (no network/framing): exchanges messages both ways until converged.
    fn drive_sync(a: &mut ContactStore, b: &mut ContactStore) {
        let mut sa = automerge::sync::State::new();
        let mut sb = automerge::sync::State::new();
        let (mut ra, mut rb) = (false, false);
        for _ in 0..SYNC_MAX_ROUNDS {
            let ma = a.sync_generate(&mut sa);
            let mb = b.sync_generate(&mut sb);
            if ma.is_none() && mb.is_none() {
                return;
            }
            if let Some(m) = ma {
                b.sync_receive(&mut sb, &m, &mut rb).unwrap();
            }
            if let Some(m) = mb {
                a.sync_receive(&mut sa, &m, &mut ra).unwrap();
            }
        }
        panic!("sync protocol did not converge within {SYNC_MAX_ROUNDS} rounds");
    }

    fn nick_map(store: &mut ContactStore) -> std::collections::HashMap<String, Option<String>> {
        store
            .list()
            .unwrap()
            .into_iter()
            .map(|c| (c.endpoint_id, c.nickname))
            .collect()
    }

    #[test]
    fn sync_protocol_converges_union_and_propagates_update() {
        let (pa, pb) = (tmp("sync-a"), tmp("sync-b"));
        let mut a = ContactStore::load_or_create(&pa).unwrap();
        let mut b = ContactStore::load_or_create(&pb).unwrap();

        // Disjoint: A knows X, B knows Y.
        a.upsert_nickname("x_endpoint", "nick-x", 1000).unwrap();
        b.upsert_nickname("y_endpoint", "nick-y", 1000).unwrap();

        drive_sync(&mut a, &mut b);

        // Converged: both stores hold the union {X, Y} with the same nicknames.
        for store in [&mut a, &mut b] {
            let m = nick_map(store);
            assert_eq!(m.get("x_endpoint"), Some(&Some("nick-x".to_string())));
            assert_eq!(m.get("y_endpoint"), Some(&Some("nick-y".to_string())));
        }

        // Re-sync when already identical → converges immediately.
        drive_sync(&mut a, &mut b);

        // Change propagation: owner of X changes the nickname (owner-only, no conflict) → sync → B sees the new value.
        a.upsert_nickname("x_endpoint", "nick-x-baru", 2000).unwrap();
        drive_sync(&mut a, &mut b);
        assert_eq!(
            nick_map(&mut b).get("x_endpoint"),
            Some(&Some("nick-x-baru".to_string())),
            "owner update must propagate to the peer via the sync protocol"
        );

        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    fn own_store(name: &str) -> (std::path::PathBuf, ContactStore, String, String) {
        let path = tmp(name);
        let mut store = ContactStore::load_or_create(&path).unwrap();
        let key = iroh::SecretKey::generate();
        let id = key.public().to_string();
        let enc = "ab".repeat(32);
        let sig = crate::util::to_hex(&key.sign(enc.as_bytes()).to_bytes());
        store.upsert_nickname(&id, "nick-diri", 1000).unwrap();
        store.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();
        (path, store, id, enc)
    }

    #[test]
    fn peer_removal_of_own_entry_is_reasserted_and_spreads_back() {
        let (pa, mut a, id, enc) = own_store("own-a");
        let pb = tmp("own-b");
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        drive_sync(&mut a, &mut b);
        assert_eq!(b.enc_pubkey_of(&id), Some(enc.clone()));

        b.remove(&id).unwrap();
        drive_sync(&mut a, &mut b);

        for store in [&mut a, &mut b] {
            assert!(store.is_known(&id), "self entry must return on both sides");
            assert_eq!(store.enc_pubkey_of(&id), Some(enc.clone()));
            assert_eq!(store.nickname_of(&id), Some("nick-diri".to_string()));
        }
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn peer_overwrite_of_own_enc_pubkey_is_restored() {
        let (pa, mut a, id, enc) = own_store("own-ow-a");
        let pb = tmp("own-ow-b");
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        drive_sync(&mut a, &mut b);

        b.set(&id, "enc_pubkey", &"cd".repeat(32), now_ms()).unwrap();
        drive_sync(&mut a, &mut b);

        assert_eq!(a.enc_pubkey_of(&id), Some(enc.clone()));
        assert_eq!(b.enc_pubkey_of(&id), Some(enc));
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn own_entry_cannot_be_removed_locally_and_others_still_can() {
        let (pa, mut a, id, _) = own_store("own-rm");
        assert!(a.remove(&id).is_err());
        assert!(a.is_known(&id));

        a.upsert("y_endpoint", 1000).unwrap();
        a.remove("y_endpoint").unwrap();
        assert!(!a.is_known("y_endpoint"));
        assert!(!a.ensure_own().unwrap(), "intact self entry must not be rewritten");
        std::fs::remove_file(&pa).ok();
    }

    #[test]
    fn two_daemons_with_same_identity_and_different_nicknames_converge() {
        let key = iroh::SecretKey::generate();
        let id = key.public().to_string();
        let enc = "ab".repeat(32);
        let sig = crate::util::to_hex(&key.sign(enc.as_bytes()).to_bytes());
        let (pa, pb) = (tmp("same-id-a"), tmp("same-id-b"));
        let mut a = ContactStore::load_or_create(&pa).unwrap();
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        a.upsert_nickname(&id, "nama-a", 1000).unwrap();
        a.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();
        b.upsert_nickname(&id, "nama-b", 1000).unwrap();
        b.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();

        drive_sync(&mut a, &mut b);
        assert!(!a.ensure_own().unwrap() && !b.ensure_own().unwrap());
        drive_sync(&mut a, &mut b);

        assert_eq!(a.nickname_of(&id), b.nickname_of(&id));
        assert_eq!(a.enc_pubkey_of(&id), Some(enc.clone()));
        assert_eq!(b.enc_pubkey_of(&id), Some(enc));
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn nickname_change_after_boot_is_the_one_reasserted() {
        let (pa, mut a, id, _) = own_store("own-nick");
        a.upsert_nickname(&id, "nama-baru", 2000).unwrap();
        a.inner.delete(&format!("contact:{id}:nickname")).unwrap();
        assert!(a.ensure_own().unwrap());
        assert_eq!(a.nickname_of(&id), Some("nama-baru".to_string()));
        std::fs::remove_file(&pa).ok();
    }

    #[test]
    fn auto_delete_propagates_to_peer_via_sync() {
        let (pa, pb, pc) = (tmp("gc-a"), tmp("gc-b"), tmp("gc-c"));
        let mut a = ContactStore::load_or_create(&pa).unwrap();
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        let mut c = ContactStore::load_or_create(&pc).unwrap();

        let dead_id = "dead_dust_endpoint";
        a.upsert_nickname(dead_id, "123456", 1000).unwrap();
        drive_sync(&mut a, &mut b);
        drive_sync(&mut b, &mut c);
        assert!(b.is_known(dead_id));
        assert!(c.is_known(dead_id));

        // Node A auto-deletes the dead contact; tombstone propagates to B and then to C (no resurrection).
        let removed = a.remove_many(&[dead_id.to_string()]);
        assert_eq!(removed, vec![dead_id.to_string()]);
        drive_sync(&mut a, &mut b);
        assert!(!b.is_known(dead_id), "delete must propagate to B");
        drive_sync(&mut b, &mut c);
        assert!(!c.is_known(dead_id), "delete must propagate to C without resurrection");
        assert!(!b.is_known(dead_id), "B must stay clean after syncing with C");

        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
        std::fs::remove_file(&pc).ok();
    }
}
