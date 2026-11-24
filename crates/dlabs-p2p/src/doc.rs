//! `doc` pipe: opaque CRDT-LWW shared state (Automerge, flat string key→value).
//! Live wire is a full automerge snapshot; catch-up via `merge_sync`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use automerge::{
    sync::{self, SyncDoc},
    transaction::Transactable,
    AutoCommit, ReadDoc, ScalarValue, Value, ROOT,
};
use axum::{
    extract::{Query, State},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use serde_json::json;
use tracing::warn;

use crate::crypto::{decrypt, derive_shared_key, encrypt};
use crate::fabric::ensure_subscribed;
use crate::state::{Node, TopicMode};
use crate::util::{atomic_write, bad_request, emit, from_hex, to_hex};

/// Marker for an encrypted doc value: `\x01dlenc1:{hex(nonce)}:{hex(ciphertext)}`; plaintext JSON never starts with `\x01`.
const ENC_PREFIX: &str = "\u{1}dlenc1:";

#[cfg(test)]
mod wire_tests {
    use super::DocStore;
    use crate::fabric::GOSSIP_PAYLOAD_LIMIT;

    /// Wire is a full snapshot per put, so the size guard in `write_and_broadcast` is reachable by ordinary chats.
    #[test]
    fn ordinary_chat_passes_gossip_frame_limit() {
        let path = std::env::temp_dir().join(format!("p2pd-wire-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("create store");

        let mut lewat_pada = 0usize;
        for i in 1..=2000usize {
            // Text must vary; identical sentences compress to almost nothing in Automerge.
            store
                .put(
                    &format!("msg:{i:04}"),
                    &format!(
                        r#"{{"text":"pesan ke-{i} {}","ts":{}}}"#,
                        "abcdefghij".repeat(1 + i % 5),
                        1_755_000_000u64 + i as u64
                    ),
                )
                .expect("put");
            if store.save_bytes().len() >= GOSSIP_PAYLOAD_LIMIT {
                lewat_pada = i;
                break;
            }
        }
        let ukuran = store.save_bytes().len();
        let _ = std::fs::remove_file(&path);

        assert!(
            lewat_pada > 0,
            "2000 messages did not pass the limit (snapshot {ukuran} bytes) — test assumption needs review"
        );
        assert!(
            lewat_pada <= 1000,
            "percakapan melewati batas frame gossip baru di pesan ke-{lewat_pada} \
             (angka acuan: 466); kalau angkanya melonjak sebesar ini, penjagaan ukuran \
             berubah jadi kasus pinggiran dan alasannya harus ditulis ulang"
        );
    }

    /// Bytes returned for broadcast equal the bytes written to disk.
    #[test]
    fn written_bytes_equal_broadcast_bytes() {
        let path = std::env::temp_dir().join(format!("p2pd-save1-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("create store");
        for i in 0..50 {
            store.put(&format!("msg:{i}"), &format!(r#"{{"text":"halo {i}"}}"#)).expect("put");
        }

        let disiarkan = store.save_returning_bytes().expect("save");
        let di_disk = std::fs::read(&path).expect("read file");
        let _ = std::fs::remove_file(&path);

        assert!(!disiarkan.is_empty(), "empty snapshot — test checks nothing");
        assert_eq!(disiarkan, di_disk, "wire bytes and disk bytes differ");
    }

    /// `key_count()` matches `entries()` without reading values.
    #[test]
    fn key_count_agrees_with_entries() {
        let path = std::env::temp_dir().join(format!("p2pd-count-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("create store");
        assert_eq!(store.key_count(), 0, "new doc must be empty");
        for i in 0..37 {
            store.put(&format!("k{i}"), "v").expect("put");
        }
        store.delete("k0").expect("delete");
        let lewat_entries = store.entries().expect("entries").len();
        let lewat_count = store.key_count();
        let _ = std::fs::remove_file(&path);

        assert_eq!(lewat_count, 36);
        assert_eq!(lewat_count, lewat_entries);
    }

    /// Loading a doc must not create its file.
    #[test]
    fn loading_doc_does_not_create_its_file() {
        let path = std::env::temp_dir().join(format!("p2pd-nofile-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let mut store = DocStore::load_or_create(&path).expect("load");
        assert!(store.entries().expect("entries").is_empty());
        assert!(
            !path.exists(),
            "reading a missing doc left a file behind — resubscribe-from-disk would revive it"
        );

        // A real write still creates the file.
        store.put("k", "v").expect("put");
        store.save().expect("save");
        let ada = path.exists();
        let _ = std::fs::remove_file(&path);
        assert!(ada, "tulis sungguhan HARUS membuat berkasnya");
    }

    /// Gate: a failed merge of a non-automerge sentinel must leave the receiving doc untouched.
    #[test]
    fn failed_merge_applies_no_partial_change() {
        let path = std::env::temp_dir().join(format!("p2pd-gate-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("create store");
        for i in 1..=20 {
            store
                .put(&format!("k{i}"), &format!(r#"{{"v":{i}}}"#))
                .expect("put");
        }
        let entries_awal = store.entries().expect("entries");
        let heads_awal = store.heads_hex();
        let snapshot_awal = store.save_bytes();

        // (a) sentinel: first byte 'D', not the automerge chunk magic (0x85 0x6f 0x4a 0x83).
        let sentinel = b"DLSENT1\n{\"v\":1,\"m\":\"doc\",\"t\":\"aa\",\"f\":\"bb\",\"g\":\"cc\",\"ts\":1}";
        assert!(store.merge(sentinel).is_err(), "sentinel must be rejected as a snapshot");
        assert_eq!(store.entries().expect("entries"), entries_awal, "doc content must not change");
        assert_eq!(store.heads_hex(), heads_awal, "heads must not change");

        // (b) valid automerge chunk truncated in half: header and magic are intact.
        let separuh = &snapshot_awal[..snapshot_awal.len() / 2];
        assert!(store.merge(separuh).is_err(), "truncated snapshot must be rejected");
        assert_eq!(store.entries().expect("entries"), entries_awal, "doc content must not change");
        assert_eq!(store.heads_hex(), heads_awal, "heads must not change");

        // (c) the doc is still usable after both failures.
        store.put("k21", r#"{"v":21}"#).expect("put after failed merge");
        assert_eq!(store.entries().expect("entries").len(), entries_awal.len() + 1);

        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod enc_tests {
    use super::{dec_value, enc_value, ENC_PREFIX};

    #[test]
    fn encrypt_decrypt_roundtrip_and_plaintext_passthrough() {
        let key = [7u8; 32];
        let plain = r#"{"text":"rahasia halo"}"#;
        let stored = enc_value(&[key], plain);
        assert!(stored.starts_with(ENC_PREFIX), "must carry the encryption marker");
        assert_ne!(stored, plain, "stored value must be ciphertext, not plaintext");
        assert_eq!(dec_value(&[key], &stored), plain, "roundtrip must return plaintext");
        // No key: plaintext passes through unchanged.
        assert_eq!(enc_value(&[], plain), plain);
        assert_eq!(dec_value(&[], plain), plain);
        // Marked but wrong key: returned as-is, no crash.
        assert_eq!(dec_value(&[[9u8; 32]], &stored), stored);
    }

    /// One doc holds messages from several key epochs.
    #[test]
    fn old_key_still_opens_history_after_rotation() {
        let lama = [1u8; 32];
        let baru = [2u8; 32];
        let sebelum_rotasi = enc_value(&[lama], "pesan lama");

        // After rotation the key list is [new, old], newest first.
        let daftar = [baru, lama];
        let sesudah_rotasi = enc_value(&daftar, "pesan baru");

        assert_eq!(dec_value(&daftar, &sebelum_rotasi), "pesan lama", "history must survive");
        assert_eq!(dec_value(&daftar, &sesudah_rotasi), "pesan baru");

        // A removed member holds only the old key: new messages must not open.
        assert_eq!(dec_value(&[lama], &sesudah_rotasi), sesudah_rotasi);
        // New messages are encrypted with the first key.
        assert_eq!(dec_value(&[baru], &sesudah_rotasi), "pesan baru");
    }
}

/// Encrypts with the topic's newest key (first element); an empty list leaves plaintext.
fn enc_value(keys: &[[u8; 32]], value: &str) -> String {
    match keys.first() {
        Some(k) => {
            let (ct, nonce) = encrypt(k, value.as_bytes());
            format!("{ENC_PREFIX}{}:{}", to_hex(&nonce), to_hex(&ct))
        }
        None => value.to_string(),
    }
}

/// Decrypts a marked value with ANY topic key (old epochs share the doc after rotation); unmarked or unmatched values return as-is.
fn dec_value(keys: &[[u8; 32]], stored: &str) -> String {
    let Some(rest) = stored.strip_prefix(ENC_PREFIX) else {
        return stored.to_string();
    };
    if let Some((nh, ch)) = rest.split_once(':') {
        if let (Some(nonce), Some(ct)) = (from_hex(nh), from_hex(ch)) {
            for k in keys {
                if let Some(pt) = decrypt(k, &ct, &nonce) {
                    return String::from_utf8_lossy(&pt).to_string();
                }
            }
        }
    }
    stored.to_string()
}

pub(crate) struct DocStore {
    doc: AutoCommit,
    path: PathBuf,
}

impl DocStore {
    /// Loads from disk or creates an empty in-memory doc; deliberately writes nothing so a mere read cannot resurrect a forgotten topic.
    pub(crate) fn load_or_create(path: &Path) -> Result<Self> {
        let doc = if path.exists() {
            let bytes = std::fs::read(path).with_context(|| format!("read doc store {path:?}"))?;
            AutoCommit::load(&bytes).context("parse automerge document")?
        } else {
            AutoCommit::new()
        };
        Ok(DocStore {
            doc,
            path: path.to_path_buf(),
        })
    }

    pub(crate) fn put(&mut self, key: &str, value_json: &str) -> Result<()> {
        self.doc.put(&ROOT, key, value_json)?;
        Ok(())
    }

    pub(crate) fn delete(&mut self, key: &str) -> Result<()> {
        self.doc.delete(&ROOT, key)?;
        Ok(())
    }

    /// One string entry; `None` if absent or not a string.
    pub(crate) fn get(&mut self, key: &str) -> Result<Option<String>> {
        Ok(match self.doc.get(&ROOT, key)? {
            Some((Value::Scalar(s), _)) => match s.as_ref() {
                ScalarValue::Str(s) => Some(s.to_string()),
                _ => None,
            },
            _ => None,
        })
    }

    /// All string entries sorted by key; non-string values skipped.
    pub(crate) fn entries(&mut self) -> Result<Vec<(String, String)>> {
        let keys: Vec<String> = self.doc.keys(&ROOT).collect();
        let mut out = Vec::with_capacity(keys.len());
        for key in keys {
            let value = match self.doc.get(&ROOT, &key)? {
                Some((Value::Scalar(s), _)) => match s.as_ref() {
                    ScalarValue::Str(s) => s.to_string(),
                    _ => continue,
                },
                _ => continue,
            };
            out.push((key, value));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        self.save_returning_bytes()?;
        Ok(())
    }

    /// Saves to disk and returns those exact bytes (one serialization for disk and wire).
    pub(crate) fn save_returning_bytes(&mut self) -> Result<Vec<u8>> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let bytes = self.doc.save();
        atomic_write(&self.path, &bytes)
            .with_context(|| format!("write doc store {:?}", self.path))?;
        Ok(bytes)
    }

    /// Key count without reading values.
    pub(crate) fn key_count(&mut self) -> usize {
        self.doc.keys(&ROOT).count()
    }

    pub(crate) fn save_bytes(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    /// Content fingerprint of the doc.
    #[cfg(test)]
    pub(crate) fn heads_hex(&mut self) -> String {
        self.doc
            .get_heads()
            .iter()
            .map(|h| h.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(crate) fn merge(&mut self, other_bytes: &[u8]) -> Result<()> {
        let mut other = AutoCommit::load(other_bytes).context("parse other automerge doc")?;
        self.doc.merge(&mut other).context("merge automerge")?;
        Ok(())
    }

    /// Next incremental Automerge sync message for the peer behind `st`; `None` when nothing is left to send.
    pub(crate) fn sync_generate(&mut self, st: &mut sync::State) -> Option<Vec<u8>> {
        self.doc.sync().generate_sync_message(st).map(|m| m.encode())
    }

    /// Applies one peer sync message; returns `true` if heads changed.
    pub(crate) fn sync_receive(&mut self, st: &mut sync::State, bytes: &[u8]) -> Result<bool> {
        let msg = sync::Message::decode(bytes).context("decode automerge sync message")?;
        let before = self.doc.get_heads();
        self.doc
            .sync()
            .receive_sync_message(st, msg)
            .context("apply automerge sync message")?;
        Ok(self.doc.get_heads() != before)
    }
}

fn doc_path(dir: &Path, topic: &str) -> PathBuf {
    dir.join(format!("{topic}.automerge"))
}

/// Fetches the store from the map, lazy-loading from disk; `topic` is already validated hex.
pub(crate) fn get_or_load<'a>(
    map: &'a mut HashMap<String, DocStore>,
    dir: &Path,
    topic: &str,
) -> Result<&'a mut DocStore> {
    if !map.contains_key(topic) {
        let store = DocStore::load_or_create(&doc_path(dir, topic))?;
        map.insert(topic.to_string(), store);
    }
    Ok(map.get_mut(topic).expect("just inserted"))
}

/// Merges an incoming snapshot, saves, and emits `change` for new or changed keys.
pub(crate) async fn merge_and_emit(
    node: &Node,
    topic: &str,
    snapshot: &[u8],
    topic_keys: &[[u8; 32]],
) -> Result<()> {
    let events = &node.events;
    // Forget gate, checked inside the `docs` lock shared with `forget` so a merge cannot recreate a just-forgotten doc.
    let mut map = node.docs.lock().await;
    if node.forgotten.lock().await.contains(topic) {
        anyhow::bail!("topic is being forgotten — merge rejected");
    }
    let store = get_or_load(&mut map, &node.docs_dir, topic)?;
    let before: HashMap<String, String> = store.entries()?.into_iter().collect();
    store.merge(snapshot)?;
    store.save()?;
    let after = store.entries()?;
    for (key, value) in &after {
        if before.get(key) != Some(value) {
            // Emit plaintext; the stored value is ciphertext.
            emit(events, json!({ "type": "change", "topic": topic, "key": key, "value": dec_value(topic_keys, value) }));
        }
    }
    for key in before.keys() {
        if !after.iter().any(|(k, _)| k == key) {
            emit(events, json!({ "type": "change", "topic": topic, "key": key, "value": null }));
        }
    }
    Ok(())
}


#[derive(Deserialize)]
pub(crate) struct JoinDocReq {
    topic: String,
    #[serde(default)]
    members: Vec<String>,
}

pub(crate) async fn join_doc(State(node): State<Node>, Json(req): Json<JoinDocReq>) -> impl IntoResponse {
    // Clear the forget gate before `ensure_subscribed` (its catch-up would be rejected), inside the `docs` lock shared with `forget`.
    {
        let mut map = node.docs.lock().await;
        unforget_locked(&node, &mut map, &req.topic).await;
    }
    let bootstrap: Vec<EndpointId> = req.members.iter().filter_map(|m| m.parse().ok()).collect();
    if let Err(e) = ensure_subscribed(&node, &req.topic, TopicMode::MergeDoc, bootstrap.clone()).await {
        return bad_request(&e.to_string());
    }

    // Create the topic file now so `resubscribe_missing_topics` finds it after restart; the explicit `save()` is required because `load_or_create` writes nothing.
    {
        let mut map = node.docs.lock().await;
        // Clear the gate again: a `forget` may land during the long await in `ensure_subscribed`.
        unforget_locked(&node, &mut map, &req.topic).await;
        match get_or_load(&mut map, &node.docs_dir, &req.topic).and_then(|s| s.save()) {
            Ok(()) => {}
            Err(e) => return bad_request(&e.to_string()),
        }
    }

    // Proactive catch-up to online members only, to avoid dial timeouts on offline peers.
    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    for peer in bootstrap {
        if !online.contains(&peer.to_string()) {
            continue;
        }
        let n = node.clone();
        let tp = req.topic.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::merge_sync::sync_with_peer(&n, &tp, peer).await {
                warn!(topic = %tp, peer = %peer, error = %e, "proactive join catch-up failed");
            }
        });
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocPutReq {
    topic: String,
    key: String,
    value: String,
}

/// `POST /docs/put` — single key; thin wrapper over `put_entries` so there is one write path.
pub(crate) async fn doc_put(State(node): State<Node>, Json(req): Json<DocPutReq>) -> impl IntoResponse {
    put_entries(
        &node,
        &req.topic,
        vec![DocEntry {
            key: req.key,
            value: req.value,
        }],
    )
    .await
}

#[derive(Deserialize)]
pub(crate) struct DocEntry {
    key: String,
    value: String,
}

#[derive(Deserialize)]
pub(crate) struct DocPutManyReq {
    topic: String,
    entries: Vec<DocEntry>,
}

/// Max keys per batch call, sized by the 512-slot `node.events` bus (one `change` event per key) and the `node.docs` lock hold time.
const MAX_PUT_MANY: usize = 100;

/// `POST /docs/put_many` — many keys, ONE save and ONE broadcast.
pub(crate) async fn doc_put_many(
    State(node): State<Node>,
    Json(req): Json<DocPutManyReq>,
) -> impl IntoResponse {
    if req.entries.len() > MAX_PUT_MANY {
        return bad_request(&format!(
            "terlalu banyak entri: {} (batas {MAX_PUT_MANY})",
            req.entries.len()
        ));
    }
    put_entries(&node, &req.topic, req.entries).await
}

async fn put_entries(node: &Node, topic: &str, entries: Vec<DocEntry>) -> axum::response::Response {
    if entries.is_empty() {
        return bad_request("entries empty");
    }
    // Encrypt values before save+broadcast when the topic has a key; the wire carries ciphertext.
    let topic_keys = node.keys_for_topic(topic).await;
    let stored: Vec<(String, String)> = entries
        .iter()
        .map(|e| (e.key.clone(), enc_value(&topic_keys, &e.value)))
        .collect();
    let hasil = write_and_broadcast(node, topic, |store| {
        for (key, value) in &stored {
            store.put(key, value)?;
        }
        Ok(())
    })
    .await;
    match hasil {
        Ok(disiarkan) => {
            // Emit plaintext to local SSE, one `change` event per key.
            for e in &entries {
                emit(
                    &node.events,
                    json!({ "type": "change", "topic": topic, "key": e.key, "value": e.value }),
                );
            }
            // `disiarkan:false` = stored locally but not broadcast (topic not subscribed).
            Json(json!({ "ok": true, "written": entries.len(), "disiarkan": disiarkan })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct DocForgetReq {
    topic: String,
}

/// Clears the forget gate for a topic while the caller already holds the `docs` lock (the `&mut HashMap` proves it).
async fn unforget_locked(node: &Node, _map: &mut HashMap<String, DocStore>, topic: &str) {
    let mut set = node.forgotten.lock().await;
    if !set.is_empty() {
        set.remove(topic);
    }
}

/// `POST /docs/forget` — forgets one doc topic locally (peers keep their copies); blob bytes are left to custody TTL/LRU.
pub(crate) async fn doc_forget(
    State(node): State<Node>,
    Json(req): Json<DocForgetReq>,
) -> impl IntoResponse {
    let topic = req.topic;
    if topic.is_empty() {
        return bad_request("topic empty");
    }

    let path = doc_path(&node.docs_dir, &topic);
    // Check-then-delete and gate setting must share one `docs` lock, taken in the same order as `merge_and_emit`.
    let (ada_berkas, galat_hapus) = {
        let mut map = node.docs.lock().await;
        node.forgotten.lock().await.insert(topic.clone());
        map.remove(&topic);
        match std::fs::remove_file(&path) {
            Ok(()) => (true, None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, None),
            Err(e) => {
                warn!(topic = %topic, error = %e, "removing doc file failed");
                (true, Some(e.to_string()))
            }
        }
    };

    // Unsubscribe: drop the sender AND abort the reader; continue whatever the file removal result, reported in the body.
    let tersubscribe = node.topics.lock().await.remove(&topic).is_some();
    if let Some((h, _)) = node.topic_readers.lock().await.remove(&topic) {
        h.abort();
    }
    node.topic_keys.lock().await.remove(&topic);
    node.topic_members.lock().await.remove(&topic);
    // Announce online peers of this topic as down, as `reader_cleanup` does.
    let dijatuhkan = node.online_peers.lock().await.remove(&topic).unwrap_or_default();
    for peer in dijatuhkan {
        if !node.peer_online_elsewhere(&topic, &peer).await {
            emit(
                &node.events,
                json!({ "type": "presence", "topic": topic, "peer": peer, "online": false }),
            );
        }
    }

    emit(&node.events, json!({ "type": "doc_forgotten", "topic": topic }));
    Json(json!({
        "ok": galat_hapus.is_none(),
        "berkas_dihapus": ada_berkas && galat_hapus.is_none(),
        "langganan_dicabut": tersubscribe,
        "galat": galat_hapus
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocDeleteReq {
    topic: String,
    key: String,
}

pub(crate) async fn doc_delete(
    State(node): State<Node>,
    Json(req): Json<DocDeleteReq>,
) -> impl IntoResponse {
    match write_and_broadcast(&node, &req.topic, |store| store.delete(&req.key)).await {
        Ok(disiarkan) => {
            emit(&node.events, json!({ "type": "change", "topic": req.topic, "key": req.key, "value": null }));
            Json(json!({ "ok": true, "disiarkan": disiarkan })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

/// Applies a local mutation, saves, and broadcasts the full snapshot; `true` if it crossed the wire, `false` if only stored locally.
async fn write_and_broadcast(
    node: &Node,
    topic: &str,
    mutate: impl FnOnce(&mut DocStore) -> Result<()>,
) -> Result<bool> {
    let snapshot = {
        let mut map = node.docs.lock().await;
        // Writing to a topic clears its forget gate, inside the `docs` lock so it and `forget` exclude each other.
        unforget_locked(node, &mut map, topic).await;
        let store = get_or_load(&mut map, &node.docs_dir, topic)?;
        // Drop the half-mutated store while the lock is held so a failed mutation cannot leak ghost keys into later writes.
        if let Err(e) = mutate(store) {
            map.remove(topic);
            return Err(e);
        }
        // One serialization for disk and wire.
        let store = map.get_mut(topic).expect("used just above");
        store.save_returning_bytes()?
    };
    let sender = {
        let topics = node.topics.lock().await;
        match topics.get(topic) {
            Some((s, TopicMode::MergeDoc, _)) => Some(s.clone()),
            _ => None,
        }
    };
    // Snapshots over the gossip frame limit must not be broadcast (`write_frame` would kill neighbor connections); push via merge-sync ALPN to online neighbors instead.
    if snapshot.len() >= crate::fabric::GOSSIP_PAYLOAD_LIMIT {
        warn!(
            topic,
            size = snapshot.len(),
            limit = crate::fabric::GOSSIP_PAYLOAD_LIMIT,
            "doc snapshot exceeds the gossip frame limit — broadcast skipped, nudge + push via merge-sync"
        );
        // The nudge propagates through the swarm, the directed push reaches ≤8 known peers; both run. Generation = snapshot fingerprint, to dedupe pulls.
        let gen = to_hex(&Sha256::digest(&snapshot))[..16].to_string();
        crate::fabric::broadcast_sentinel(node, topic, TopicMode::MergeDoc, &gen).await;
        crate::fabric::resync_topic(
            node,
            topic,
            TopicMode::MergeDoc,
            crate::fabric::ResyncReason::Dorongan,
        )
        .await;
        Ok(true)
    } else if let Some(sender) = sender {
        if let Err(e) = sender.broadcast(Bytes::from(snapshot)).await {
            warn!(topic, error = %e, "doc snapshot broadcast failed");
        }
        Ok(true)
    } else {
        // No subscription: written to disk but never broadcast. `warn` rather than `Err` since the write did persist; `resubscribe_missing_topics` recovers it.
        warn!(
            topic,
            "doc written to an UNSUBSCRIBED topic — stored locally, not broadcast; waiting for periodic resubscribe"
        );
        Ok(false)
    }
}

#[derive(Deserialize)]
pub(crate) struct DocKeyReq {
    topic: String,
    #[serde(default)]
    peer: Option<String>,
    #[serde(default)]
    key_hex: Option<String>,
}

/// `POST /docs/key` — registers a topic key: `{topic, peer}` (1:1, ECDH from the peer's verified enc_pubkey) or `{topic, key_hex}` (group symmetric key).
pub(crate) async fn set_doc_key(
    State(node): State<Node>,
    Json(req): Json<DocKeyReq>,
) -> impl IntoResponse {
    if crate::util::parse_topic(&req.topic).is_none() {
        return bad_request("topic is not 32-byte hex");
    }
    let key: [u8; 32] = if let Some(kh) = req.key_hex.filter(|s| !s.is_empty()) {
        match crate::util::decode_hex32(&kh) {
            Some(k) => k,
            None => return bad_request("key_hex is not 32-byte hex"),
        }
    } else if let Some(peer) = req.peer.filter(|s| !s.is_empty()) {
        let peer_pub = node.contacts.lock().await.enc_pubkey_of(&peer);
        let Some(peer_pub) = peer_pub else {
            return bad_request("peer unknown / enc_pubkey not verified");
        };
        match derive_shared_key(&node.enc_secret, &peer_pub) {
            Some(k) => k,
            None => return bad_request("failed to derive shared key"),
        }
    } else {
        return bad_request("one of peer (1:1) or key_hex (group) is required");
    };
    node.remember_topic_key(&req.topic, key).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocEntriesQuery {
    topic: String,
}

/// `GET /docs` — topics with a `.automerge` file and at least one entry, as `{topic, count}`; values are not decrypted.
pub(crate) async fn list_docs(State(node): State<Node>) -> impl IntoResponse {
    let mut rd = match tokio::fs::read_dir(&node.docs_dir).await {
        Ok(rd) => rd,
        Err(_) => return Json(json!({ "docs": [] })).into_response(),
    };
    let mut topics = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("automerge") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            topics.push(stem.to_string());
        }
    }
    let mut out = Vec::new();
    let mut map = node.docs.lock().await;
    for topic in topics {
        match get_or_load(&mut map, &node.docs_dir, &topic).map(|s| s.key_count()) {
            Ok(count) if count > 0 => {
                out.push(json!({ "topic": topic, "count": count }));
            }
            _ => continue,
        }
    }
    Json(json!({ "docs": out })).into_response()
}

pub(crate) async fn doc_list_entries(
    State(node): State<Node>,
    Query(q): Query<DocEntriesQuery>,
) -> impl IntoResponse {
    let topic_keys = node.keys_for_topic(&q.topic).await;
    let mut map = node.docs.lock().await;
    match get_or_load(&mut map, &node.docs_dir, &q.topic).and_then(|s| s.entries()) {
        Ok(entries) => {
            // Decrypt marked values before serving.
            let obj: serde_json::Map<String, serde_json::Value> = entries
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(dec_value(&topic_keys, &v))))
                .collect();
            Json(json!({ "entries": obj })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

pub(crate) async fn doc_put_internal(node: &Node, topic: &str, key: &str, value: &str) -> anyhow::Result<()> {
    let topic_keys = node.keys_for_topic(topic).await;
    let stored_val = enc_value(&topic_keys, value);
    let key_clone = key.to_string();
    write_and_broadcast(node, topic, |store| {
        store.put(&key_clone, &stored_val)?;
        Ok(())
    }).await?;
    emit(
        &node.events,
        json!({ "type": "change", "topic": topic, "key": key, "value": value }),
    );
    Ok(())
}

pub(crate) async fn doc_put_many_internal(node: &Node, topic: &str, entries: Vec<(String, String)>) -> anyhow::Result<()> {
    let topic_keys = node.keys_for_topic(topic).await;
    let stored: Vec<(String, String)> = entries
        .iter()
        .map(|(k, v)| (k.clone(), enc_value(&topic_keys, v)))
        .collect();
    write_and_broadcast(node, topic, |store| {
        for (k, v) in &stored {
            store.put(k, v)?;
        }
        Ok(())
    }).await?;
    for (k, v) in entries {
        emit(
            &node.events,
            json!({ "type": "change", "topic": topic, "key": k, "value": v }),
        );
    }
    Ok(())
}

pub(crate) async fn doc_delete_internal(node: &Node, topic: &str, key: &str) -> anyhow::Result<()> {
    write_and_broadcast(node, topic, |store| store.delete(key)).await?;
    emit(
        &node.events,
        json!({ "type": "change", "topic": topic, "key": key, "value": null }),
    );
    Ok(())
}

pub(crate) async fn doc_get_entries_internal(node: &Node, topic: &str) -> anyhow::Result<HashMap<String, String>> {
    let topic_keys = node.keys_for_topic(topic).await;
    let mut map = node.docs.lock().await;
    let store = get_or_load(&mut map, &node.docs_dir, topic)?;
    let entries = store.entries()?;
    Ok(entries.into_iter().map(|(k, v)| (k, dec_value(&topic_keys, &v))).collect())
}

pub(crate) async fn join_doc_internal(node: &Node, topic: &str, members: &[String]) -> anyhow::Result<()> {
    {
        let mut map = node.docs.lock().await;
        unforget_locked(node, &mut map, topic).await;
    }
    let bootstrap: Vec<EndpointId> = members.iter().filter_map(|m| m.parse().ok()).collect();
    ensure_subscribed(node, topic, TopicMode::MergeDoc, bootstrap.clone()).await?;

    {
        let mut map = node.docs.lock().await;
        unforget_locked(node, &mut map, topic).await;
        get_or_load(&mut map, &node.docs_dir, topic)?.save()?;
    }

    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    for peer in bootstrap {
        if !online.contains(&peer.to_string()) {
            continue;
        }
        let n = node.clone();
        let tp = topic.to_string();
        tokio::spawn(async move {
            let _ = crate::merge_sync::sync_with_peer(&n, &tp, peer).await;
        });
    }
    Ok(())
}
