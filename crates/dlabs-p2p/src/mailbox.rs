//! `mailbox` pipe: 1:1 opaque encrypted messages (X25519 ECDH + ChaCha20 + ed25519 sig), at-least-once,
//! store-and-forward via swarm. The kernel never interprets `app`/`msg_type`/`payload`.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use axum::{extract::State, response::IntoResponse, Json};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::crypto::{decrypt, derive_shared_key, encrypt};
use crate::state::Node;
use crate::util::{
    atomic_write, b64_decode, b64_encode, bad_request, decode_hex32, emit, now_ms, to_hex,
    verify_ed25519,
};

pub(crate) const MAILBOX_ALPN: &[u8] = b"dlabsos/p2p/mailbox/0";
pub(crate) const MAILBOX_RELAY_ALPN: &[u8] = b"dlabsos/p2p/mailbox-relay/0";

/// Strongly typed representation of an incoming mailbox message.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MailboxIncoming {
    pub app: String,
    pub msg_type: String,
    pub id: String,
    pub payload: String,
    pub sender: String,
}

/// 2 MiB: a 400 KB payload grows via JSON escaping and the outer base64 wrapper before reaching the wire.
const MAX_MAILBOX_ENVELOPE: usize = 2 * 1024 * 1024;
const MAX_PAYLOAD_BYTES: usize = 400 * 1024;
const MAX_PER_SENDER_RECIPIENT: usize = 50;
const MAX_TOTAL_DISK_BYTES: u64 = 50 * 1024 * 1024;
const MAX_TTL_SECS: u64 = 7 * 24 * 3600;
const MAX_PROXIES_PER_MESSAGE: usize = 3;
const MAX_SEEN_ENTRIES: usize = 4096;
/// Inbox cap; messages that do not fit are rejected so the sender keeps them in its outbox (see `has_room`).
const DEFAULT_MAX_INBOX_DISK_BYTES: u64 = 50 * 1024 * 1024;
/// Per-sender share, so one peer cannot fill the whole inbox.
const DEFAULT_MAX_INBOX_PER_SENDER_BYTES: u64 = 5 * 1024 * 1024;

/// Env overrides let a harness hit the rejection path without sending tens of megabytes.
fn max_inbox_disk_bytes() -> u64 {
    env_u64("P2P_MAILBOX_INBOX_MAX_BYTES")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_INBOX_DISK_BYTES)
}

fn max_inbox_per_sender_bytes() -> u64 {
    env_u64("P2P_MAILBOX_INBOX_PER_SENDER_BYTES")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_INBOX_PER_SENDER_BYTES)
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok().and_then(|v| v.trim().parse().ok())
}
const DIRECT_DIAL_TIMEOUT: Duration = Duration::from_secs(4);

/// Wire envelope (identical for direct and relay; a proxy forwards an opaque blob).
///
/// `Vec<u8>` serializes to a JSON number array (~4 wire bytes per byte), so large payloads exceeded the
/// envelope cap. Small payloads keep `ciphertext` (old wire); large ones use `c64` (base64). An old peer
/// reads `ciphertext` as empty and rejects at signature verification, failing cleanly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MailboxWire {
    pub(crate) recipient: String,
    /// `{sender}:{app}:{id}`, the outbox identity.
    pub(crate) msg_id: String,
    pub(crate) sender: String,
    pub(crate) sender_enc_pubkey: String,
    #[serde(default)]
    pub(crate) ciphertext: Vec<u8>,
    /// Base64 ciphertext, used only for large payloads; absent otherwise so the wire matches old peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) c64: Option<String>,
    pub(crate) nonce: Vec<u8>,
    pub(crate) signature: String,
    pub(crate) ttl_secs: u64,
}

/// Above this size ciphertext goes as base64; below it the old form still fits the old 512 KB envelope cap.
const CIPHERTEXT_B64_THRESHOLD: usize = 100 * 1024;

impl MailboxWire {
    /// Ciphertext in whichever wire form; `None` when both are empty or the base64 is malformed.
    pub(crate) fn ciphertext_bytes(&self) -> Option<Vec<u8>> {
        match &self.c64 {
            Some(s) => b64_decode(s),
            None if !self.ciphertext.is_empty() => Some(self.ciphertext.clone()),
            None => None,
        }
    }

    /// Picks the wire form by size; call once when building the envelope.
    fn set_ciphertext(&mut self, bytes: Vec<u8>) {
        if bytes.len() > CIPHERTEXT_B64_THRESHOLD {
            self.c64 = Some(b64_encode(&bytes));
            self.ciphertext = Vec::new();
        } else {
            self.ciphertext = bytes;
            self.c64 = None;
        }
    }
}

/// Plaintext inside the ciphertext; opaque to the kernel and to relay proxies.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MailboxPlaintext {
    app: String,
    msg_type: String,
    id: String,
    payload: String,
}

/// The signature covers the raw ciphertext, so it is identical for both wire forms.
fn signing_bytes(w: &MailboxWire, ciphertext: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(ciphertext.len() + w.nonce.len() + 128);
    v.extend_from_slice(w.recipient.as_bytes());
    v.push(0);
    v.extend_from_slice(w.msg_id.as_bytes());
    v.push(0);
    // Sender enc_pubkey is signed so a MITM cannot swap it.
    v.extend_from_slice(w.sender_enc_pubkey.as_bytes());
    v.push(0);
    v.extend_from_slice(ciphertext);
    v.push(0);
    v.extend_from_slice(&w.nonce);
    v.extend_from_slice(&w.ttl_secs.to_le_bytes());
    v
}

/// `Some(ciphertext)` when the signature is valid, so callers need not decode base64 twice.
fn verify_signature(w: &MailboxWire) -> Option<Vec<u8>> {
    let bytes = w.ciphertext_bytes()?;
    verify_ed25519(&w.sender, &w.signature, &signing_bytes(w, &bytes)).then_some(bytes)
}

fn reject(msg: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({ "ok": false, "error": msg })).unwrap_or_default()
}
fn accept_ok() -> Vec<u8> {
    serde_json::to_vec(&json!({ "ok": true })).unwrap_or_default()
}


#[derive(Default)]
pub(crate) struct SeenSet {
    seen: HashSet<(String, String)>,
    order: VecDeque<(String, String)>,
    /// Persist path; `None` = in-memory only (tests). Persisted so dedupe survives restarts.
    path: Option<PathBuf>,
}

impl SeenSet {
    /// Loads from disk if present and sets the persist path.
    pub(crate) fn load_or_create(path: PathBuf) -> Self {
        let mut s = SeenSet {
            path: Some(path.clone()),
            ..Default::default()
        };
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(list) = serde_json::from_slice::<Vec<(String, String)>>(&bytes) {
                for key in list.into_iter().take(MAX_SEEN_ENTRIES) {
                    s.seen.insert(key.clone());
                    s.order.push_back(key);
                }
            }
        }
        s
    }

    fn persist(&self) {
        if let Some(path) = &self.path {
            if let Ok(bytes) = serde_json::to_vec(&self.order.iter().cloned().collect::<Vec<_>>()) {
                let _ = atomic_write(path, &bytes);
            }
        }
    }

    fn insert_if_new(&mut self, app: &str, id: &str) -> bool {
        let key = (app.to_string(), id.to_string());
        if self.seen.contains(&key) {
            return false;
        }
        self.seen.insert(key.clone());
        self.order.push_back(key);
        while self.order.len() > MAX_SEEN_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.seen.remove(&oldest);
            }
        }
        self.persist();
        true
    }

    /// Reads without marking, so `handle_final_delivery` can defer marking until the bytes are on disk.
    fn contains(&self, app: &str, id: &str) -> bool {
        self.seen.contains(&(app.to_string(), id.to_string()))
    }
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MailboxEntry {
    wire: MailboxWire,
    received_at: i64,
    expires_at: i64,
}

pub(crate) struct MailboxOutboxStore {
    dir: PathBuf,
}

impl MailboxOutboxStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("create mailbox dir {dir:?}"))?;
        Ok(Self { dir })
    }

    // Hashed like the inbox: msg_id carries ':' and Windows rejects it in a file name.
    fn path_for(&self, msg_id: &str) -> Option<PathBuf> {
        if msg_id.is_empty() {
            return None;
        }
        Some(self.dir.join(format!("{}.json", to_hex(&Sha256::digest(msg_id.as_bytes())))))
    }

    fn legacy_path_for(&self, msg_id: &str) -> Option<PathBuf> {
        let aman = !msg_id.is_empty()
            && !msg_id.contains("..")
            && !msg_id.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        aman.then(|| self.dir.join(format!("{msg_id}.json")))
    }

    fn insert(&self, env: &MailboxEntry) -> Result<()> {
        let path = self.path_for(&env.wire.msg_id).context("invalid msg_id")?;
        atomic_write(&path, &serde_json::to_vec_pretty(env)?).context("write mailbox envelope")?;
        Ok(())
    }

    fn remove(&self, msg_id: &str) {
        if let Some(path) = self.path_for(msg_id) {
            let _ = std::fs::remove_file(path);
        }
        // Entries written before hashing keep their raw name until delivered or expired.
        if let Some(path) = self.legacy_path_for(msg_id) {
            let _ = std::fs::remove_file(path);
        }
    }

    pub(crate) fn all(&self) -> Vec<MailboxEntry> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<MailboxEntry>(&b).ok())
            .collect()
    }

    fn count_for_sender_recipient(&self, sender: &str, recipient: &str) -> usize {
        self.all()
            .into_iter()
            .filter(|e| e.wire.sender == sender && e.wire.recipient == recipient)
            .count()
    }

    pub(crate) fn list_pending_for_recipient(&self, recipient: &str) -> Vec<MailboxWire> {
        self.all()
            .into_iter()
            .filter(|e| e.wire.recipient == recipient)
            .map(|e| e.wire)
            .collect()
    }

    pub(crate) fn sweep_expired(&self, now: i64) -> usize {
        let mut n = 0;
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(b) = std::fs::read(&path) else { continue };
            let Ok(env) = serde_json::from_slice::<MailboxEntry>(&b) else {
                continue;
            };
            if env.expires_at < now {
                let _ = std::fs::remove_file(&path);
                n += 1;
            }
        }
        n
    }

    fn total_disk_bytes(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    fn evict_lru_until_under(&self, cap: u64) {
        if self.total_disk_bytes() <= cap {
            return;
        }
        let mut items: Vec<(PathBuf, i64, u64)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let env: MailboxEntry = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
                Some((path, env.received_at, e.metadata().ok()?.len()))
            })
            .collect();
        items.sort_by_key(|(_, received_at, _)| *received_at);
        let mut total = self.total_disk_bytes();
        for (path, _, size) in items {
            if total <= cap {
                break;
            }
            let _ = std::fs::remove_file(&path);
            total = total.saturating_sub(size);
        }
    }
}


/// Decrypted messages awaiting pickup by the app layer.
///
/// SSE `/events` has no memory, so a message landing with no subscriber would be lost while `SeenSet`
/// already rejects the resend. Bytes land durably first; `emit()` is only a notification (as in custody).
/// Stores plaintext so draining need not derive+decrypt again.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MailboxInboxEntry {
    pub(crate) app: String,
    pub(crate) msg_type: String,
    pub(crate) id: String,
    pub(crate) payload: String,
    pub(crate) sender: String,
    pub(crate) received_at: i64,
    pub(crate) expires_at: i64,
}

pub(crate) struct MailboxInboxStore {
    dir: PathBuf,
}

impl MailboxInboxStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("create mailbox inbox dir {dir:?}"))?;
        Ok(Self { dir })
    }

    /// File name = `{first 16 hex of sender}-{sha256(app\0id)}.json`.
    ///
    /// The hash keeps sender-supplied `app`/`id` off the path; the sender prefix lets per-sender quota be
    /// computed from metadata only.
    fn sender_prefix(sender: &str) -> String {
        let bersih: String = sender
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .take(16)
            .collect();
        if bersih.len() == 16 {
            bersih
        } else {
            "0000000000000000".into()
        }
    }

    fn key_hash(app: &str, id: &str) -> String {
        let mut h = Sha256::new();
        h.update(app.as_bytes());
        h.update([0u8]);
        h.update(id.as_bytes());
        to_hex(&h.finalize())
    }

    fn path_for(&self, sender: &str, app: &str, id: &str) -> PathBuf {
        self.dir.join(format!(
            "{}-{}.json",
            Self::sender_prefix(sender),
            Self::key_hash(app, id)
        ))
    }

    /// Files for this `(app,id)` from any sender; ack only knows `(app,id)`.
    fn find_by_key(&self, app: &str, id: &str) -> Option<PathBuf> {
        let suffix = format!("-{}.json", Self::key_hash(app, id));
        std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(&suffix))
            })
    }

    /// First arrival wins: `SeenSet` only holds the last 4096 entries, so without this another sender could
    /// silently replace an unclaimed message.
    pub(crate) fn insert(&self, entry: &MailboxInboxEntry) -> Result<()> {
        if self.find_by_key(&entry.app, &entry.id).is_some() {
            return Ok(());
        }
        let path = self.path_for(&entry.sender, &entry.app, &entry.id);
        atomic_write(&path, &serde_json::to_vec_pretty(entry)?).context("write mailbox inbox")?;
        Ok(())
    }

    pub(crate) fn remove(&self, app: &str, id: &str) -> bool {
        self.find_by_key(app, id)
            .is_some_and(|p| std::fs::remove_file(p).is_ok())
    }

    /// Bytes used, metadata only and `.json` only (stray `.tmp` files must not eat quota).
    fn bytes_used(&self, sender_prefix: Option<&str>) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let Some(name) = e.file_name().to_str().map(str::to_string) else {
                    return false;
                };
                name.ends_with(".json") && sender_prefix.is_none_or(|p| name.starts_with(p))
            })
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    /// `true` if a message of `ukuran` from `sender` still fits.
    ///
    /// Rejects instead of evicting: eviction would let anyone drop unclaimed orders by sending junk, and
    /// the loss would be permanent because dedupe refuses the legitimate resend.
    pub(crate) fn has_room(&self, sender: &str, ukuran: u64) -> bool {
        let prefix = Self::sender_prefix(sender);
        self.bytes_used(None) + ukuran <= max_inbox_disk_bytes()
            && self.bytes_used(Some(&prefix)) + ukuran <= max_inbox_per_sender_bytes()
    }

    fn all(&self) -> Vec<MailboxInboxEntry> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<MailboxInboxEntry>(&b).ok())
            .collect()
    }

    /// Pending list, oldest first, so the app layer replays in arrival order.
    pub(crate) fn list(&self, app: Option<&str>, limit: usize) -> Vec<MailboxInboxEntry> {
        let mut items: Vec<MailboxInboxEntry> = self
            .all()
            .into_iter()
            .filter(|e| app.is_none_or(|a| e.app == a))
            .collect();
        items.sort_by_key(|e| e.received_at);
        items.truncate(limit);
        items
    }

    /// Metadata only; `GET /mailbox/status` need not parse the directory.
    pub(crate) fn count(&self) -> usize {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.ends_with(".json"))
            })
            .count()
    }

    /// Drops expired entries and orphaned `.tmp` files left by a dead `atomic_write`.
    pub(crate) fn sweep_expired(&self, now: i64) -> usize {
        let mut n = 0;
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) == Some("tmp") {
                let tua = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|d| d.as_secs() > 3600);
                if tua {
                    let _ = std::fs::remove_file(&path);
                }
                continue;
            }
            let Ok(b) = std::fs::read(&path) else { continue };
            let Ok(e) = serde_json::from_slice::<MailboxInboxEntry>(&b) else {
                continue;
            };
            if e.expires_at < now {
                let _ = std::fs::remove_file(&path);
                n += 1;
            }
        }
        n
    }
}

/// Disk-level view of both mailbox directories, for operator diagnostics.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MailboxDiskStats {
    pub outbox_count: usize,
    pub inbox_pending: usize,
    pub disk_bytes: u64,
    pub app_distribution: std::collections::BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MailboxCompactReport {
    pub files_removed: u64,
    pub bytes_freed: u64,
    pub remaining_outbox: u64,
    pub remaining_inbox: u64,
}

fn json_files(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
}

/// Outbox envelopes carry the app only inside `wire.msg_id` (`{sender}:{app}:{id}`).
fn entry_app(v: &Value) -> Option<String> {
    v.get("app").and_then(Value::as_str).map(str::to_string).or_else(|| {
        v.pointer("/wire/msg_id")
            .and_then(Value::as_str)
            .and_then(|m| m.split(':').nth(1))
            .map(str::to_string)
    })
}

pub(crate) fn mailbox_disk_stats(node: &Node) -> MailboxDiskStats {
    let mut stats = MailboxDiskStats {
        outbox_count: node.mailbox_outbox.all().len(),
        inbox_pending: node.mailbox_inbox.count(),
        ..Default::default()
    };
    for dir in [&node.mailbox_outbox.dir, &node.mailbox_inbox.dir] {
        for path in json_files(dir) {
            stats.disk_bytes += std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if bytes.is_empty() {
                continue;
            }
            let app = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .as_ref()
                .and_then(entry_app)
                .unwrap_or_else(|| "unknown".to_string());
            *stats.app_distribution.entry(app).or_default() += 1;
        }
    }
    stats
}

/// Evicts expired entries, entries received before `now - max_age_ms`, and empty/unreadable files.
pub(crate) fn mailbox_compact_internal(node: &Node, max_age_ms: i64, dry_run: bool) -> MailboxCompactReport {
    let now = now_ms();
    let cutoff = now - max_age_ms;
    let mut report = MailboxCompactReport::default();
    for (is_outbox, dir) in [(true, &node.mailbox_outbox.dir), (false, &node.mailbox_inbox.dir)] {
        for path in json_files(dir) {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let bytes = std::fs::read(&path).unwrap_or_default();
            let evict = bytes.is_empty() || {
                let v = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
                let ts = |top: &str, nested: &str| {
                    v.get(top)
                        .or_else(|| v.pointer(nested))
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                };
                let expires_at = ts("expires_at", "/wire/expires_at");
                let received_at = ts("received_at", "/wire/timestamp");
                (expires_at > 0 && expires_at < now) || (received_at > 0 && received_at < cutoff)
            };
            if evict {
                report.files_removed += 1;
                report.bytes_freed += size;
                if !dry_run {
                    let _ = std::fs::remove_file(&path);
                }
            } else if is_outbox {
                report.remaining_outbox += 1;
            } else {
                report.remaining_inbox += 1;
            }
        }
    }
    report
}


async fn handle_final_delivery(node: &Node, wire: MailboxWire) -> Vec<u8> {
    let Some(ciphertext) = verify_signature(&wire) else {
        return reject("signature tak valid");
    };
    let Some(shared) = derive_shared_key(&node.enc_secret, &wire.sender_enc_pubkey) else {
        return reject("gagal derive shared key");
    };
    let Some(plain_bytes) = decrypt(&shared, &ciphertext, &wire.nonce) else {
        return reject("gagal dekripsi (ditamper/kunci salah)");
    };
    let Ok(plain) = serde_json::from_slice::<MailboxPlaintext>(&plain_bytes) else {
        return reject("payload tak valid setelah dekripsi");
    };

    // ORDER MATTERS: check dedupe (no mark) -> land durably -> then mark. Marking first and dying before
    // the inbox write would lose the message and answer the resend as a duplicate.
    if node.mailbox_seen.lock().await.contains(&plain.app, &plain.id) {
        return accept_ok(); // duplikat (direct+relay dobel) — drop diam, tetap balas ok.
    }

    let now = now_ms();
    let entry = MailboxInboxEntry {
        app: plain.app.clone(),
        msg_type: plain.msg_type.clone(),
        id: plain.id.clone(),
        payload: plain.payload.clone(),
        sender: wire.sender.clone(),
        received_at: now,
        expires_at: now + (wire.ttl_secs.min(MAX_TTL_SECS) as i64) * 1000,
    };
    // Reject rather than evict: see `has_room`.
    let ukuran = (plain.payload.len() + plain.app.len() + plain.id.len() + 256) as u64;
    if !node.mailbox_inbox.has_room(&wire.sender, ukuran) {
        warn!(app = %plain.app, sender = %wire.sender, "mailbox: inbox full, message rejected (sender will retry)");
        return reject("inbox penerima penuh");
    }
    if let Err(e) = node.mailbox_inbox.insert(&entry) {
        // A failed landing must not report success; `SeenSet` is unmarked so the resend can get in.
        warn!(app = %plain.app, id = %plain.id, error = %e, "mailbox: failed to store inbox entry, message rejected");
        return reject("gagal simpan titipan di penerima");
    }
    // Safe to mark now: the bytes are on disk.
    if !node
        .mailbox_seen
        .lock()
        .await
        .insert_if_new(&plain.app, &plain.id)
    {
        // The other connection (direct vs relay) won the race; the file is single (`insert` does not overwrite), so ok without a second emit.
        return accept_ok();
    }

    let incoming = MailboxIncoming {
        app: plain.app.clone(),
        msg_type: plain.msg_type.clone(),
        id: plain.id.clone(),
        payload: plain.payload.clone(),
        sender: wire.sender.clone(),
    };

    if node.is_rust_owned(&plain.app, &plain.msg_type) {
        if let Ok(guard) = node.mailbox_listener.read() {
            if let Some(listener) = &*guard {
                listener(incoming);
            }
        }
        // Ack and remove from inbox so it is consumed by Rust and won't linger for p2p:listen
        node.mailbox_inbox.remove(&plain.app, &plain.id);
        info!(app = %plain.app, id = %plain.id, "mailbox: received and routed to Rust in-process listener");
    } else {
        // `sender` is emitted as proof, not a claim: the signature was verified against `wire.sender` and the
        // proxy path rejects `from != wire.sender`. Otherwise consumers would only have a self-declared value.
        emit(
            &node.events,
            json!({ "type": "mailbox", "app": plain.app, "msg_type": plain.msg_type, "id": plain.id, "payload": plain.payload, "sender": wire.sender }),
        );
        info!(app = %plain.app, id = %plain.id, "mailbox: received and forwarded to legacy SSE");
    }
    accept_ok()
}

/// Relay proxy side: sender must be a contact known to the proxy.
async fn handle_proxy_store(node: &Node, wire: MailboxWire, from: &str) -> Vec<u8> {
    if from != wire.sender {
        return reject("identitas koneksi tak cocok sender");
    }
    if decode_hex32(&wire.recipient).is_none() {
        return reject("recipient bukan endpoint_id valid");
    }
    if !node.contacts.lock().await.is_known(&wire.sender) {
        return reject("sender bukan kontak dikenal proxy ini");
    }
    if verify_signature(&wire).is_none() {
        return reject("signature tak valid");
    }
    if node
        .mailbox_outbox
        .count_for_sender_recipient(&wire.sender, &wire.recipient)
        >= MAX_PER_SENDER_RECIPIENT
    {
        return reject("kuota titipan penuh");
    }
    let ttl = wire.ttl_secs.min(MAX_TTL_SECS);
    let now = now_ms();
    let (msg_id, sender, recipient) = (wire.msg_id.clone(), wire.sender.clone(), wire.recipient.clone());
    let env = MailboxEntry {
        wire,
        received_at: now,
        expires_at: now + (ttl as i64) * 1000,
    };
    if let Err(e) = node.mailbox_outbox.insert(&env) {
        return reject(&format!("gagal simpan titipan: {e}"));
    }
    node.mailbox_outbox.evict_lru_until_under(MAX_TOTAL_DISK_BYTES);
    info!(msg_id, sender, recipient, "mailbox: message accepted (proxy)");
    accept_ok()
}

#[derive(Clone)]
pub(crate) struct MailboxProto {
    pub(crate) node: Node,
}
impl std::fmt::Debug for MailboxProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailboxProto").finish_non_exhaustive()
    }
}
impl iroh::protocol::ProtocolHandler for MailboxProto {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let raw = match recv.read_to_end(MAX_MAILBOX_ENVELOPE).await {
                Ok(d) => d,
                Err(_) => break,
            };
            let Ok(wire) = serde_json::from_slice::<MailboxWire>(&raw) else {
                break;
            };
            let reply = handle_final_delivery(&self.node, wire).await;
            let _ = send.write_all(&reply).await;
            let _ = send.finish();
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct MailboxRelayProto {
    pub(crate) node: Node,
}
impl std::fmt::Debug for MailboxRelayProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailboxRelayProto").finish_non_exhaustive()
    }
}
impl iroh::protocol::ProtocolHandler for MailboxRelayProto {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        // Inbound liveness proof (authenticated QUIC channel); see liveness.rs.
        crate::liveness::mark_alive(&self.node, &from).await;
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let raw = match recv.read_to_end(MAX_MAILBOX_ENVELOPE).await {
                Ok(d) => d,
                Err(_) => break,
            };
            let Ok(wire) = serde_json::from_slice::<MailboxWire>(&raw) else {
                break;
            };
            let reply = if wire.recipient == self.node.self_id {
                handle_final_delivery(&self.node, wire).await
            } else {
                handle_proxy_store(&self.node, wire, &from).await
            };
            let _ = send.write_all(&reply).await;
            let _ = send.finish();
        }
        Ok(())
    }
}


async fn send_envelope_await_ok(
    endpoint: &iroh::Endpoint,
    peer: EndpointId,
    alpn: &'static [u8],
    payload: &[u8],
    timeout: Option<Duration>,
) -> bool {
    let connect = endpoint.connect(peer, alpn);
    let conn = match timeout {
        Some(d) => match tokio::time::timeout(d, connect).await {
            Ok(Ok(c)) => c,
            _ => return false,
        },
        None => match connect.await {
            Ok(c) => c,
            Err(_) => return false,
        },
    };
    let Ok((mut send, mut recv)) = conn.open_bi().await else {
        return false;
    };
    if send.write_all(payload).await.is_err() {
        return false;
    }
    let _ = send.finish();
    let Ok(reply) = recv.read_to_end(4096).await else {
        return false;
    };
    serde_json::from_slice::<Value>(&reply)
        .ok()
        .and_then(|v| v.get("ok").and_then(Value::as_bool))
        .unwrap_or(false)
}

async fn store_via_swarm(node: &Node, wire: &MailboxWire) {
    let candidates: Vec<String> = {
        let mut store = node.contacts.lock().await;
        store
            .list()
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.endpoint_id)
            .filter(|id| id != &node.self_id && id != &wire.recipient)
            .collect()
    };
    let Ok(payload) = serde_json::to_vec(wire) else {
        return;
    };
    let mut stored = 0usize;
    for candidate in candidates {
        if stored >= MAX_PROXIES_PER_MESSAGE {
            break;
        }
        let Ok(peer) = candidate.parse::<EndpointId>() else {
            continue;
        };
        if send_envelope_await_ok(&node.endpoint, peer, MAILBOX_RELAY_ALPN, &payload, None).await {
            stored += 1;
        }
    }
    if stored == 0 {
        warn!(msg_id = %wire.msg_id, "mailbox: no proxy succeeded (all offline or rejected)");
    }
}

/// Prepares a 1:1 message and saves it to the outbox before any byte is sent; delivery is `deliver_mailbox`'s job.
pub(crate) async fn prepare_message(
    node: &Node,
    recipient: &str,
    app: &str,
    msg_type: &str,
    id: &str,
    payload: &str,
) -> Result<MailboxEntry, String> {
    let recipient_enc_pubkey = node.contacts.lock().await.enc_pubkey_of(recipient);
    let Some(recipient_enc_pubkey) = recipient_enc_pubkey else {
        return Err("recipient unknown (not synced as a contact / no enc_pubkey)".into());
    };
    let Some(shared) = derive_shared_key(&node.enc_secret, &recipient_enc_pubkey) else {
        return Err("invalid recipient enc_pubkey".into());
    };

    let plain = MailboxPlaintext {
        app: app.to_string(),
        msg_type: msg_type.to_string(),
        id: id.to_string(),
        payload: payload.to_string(),
    };
    let plain_bytes = serde_json::to_vec(&plain).map_err(|e| format!("serialize payload: {e}"))?;
    let (ciphertext, nonce) = encrypt(&shared, &plain_bytes);

    // `app` must be in msg_id: dedupe is per (app,id); without it two apps with the same id overwrite each other's outbox file.
    let msg_id = format!("{}:{}:{}", node.self_id, app, id);
    let mut wire = MailboxWire {
        recipient: recipient.to_string(),
        msg_id,
        sender: node.self_id.clone(),
        sender_enc_pubkey: node.self_enc_pubkey.clone(),
        ciphertext: Vec::new(),
        c64: None,
        nonce,
        signature: String::new(),
        ttl_secs: MAX_TTL_SECS,
    };
    // The wire form is chosen here, but the signature always covers the raw bytes.
    let sig = node
        .endpoint
        .secret_key()
        .sign(&signing_bytes(&wire, &ciphertext));
    wire.signature = to_hex(&sig.to_bytes());
    wire.set_ciphertext(ciphertext);

    // DURABLE FIRST, THEN FAST: if the outbox were written after the direct dial gave up (4 s) while
    // `POST /mailbox/send` already answered ok, the message would exist only in RAM and a sender closing
    // the app in that window would lose it with no sign. Cost: every 1:1 send writes one file, even those
    // that succeed at once.
    let ttl = wire.ttl_secs.min(MAX_TTL_SECS);
    let now = now_ms();
    let entry = MailboxEntry {
        wire: wire.clone(),
        received_at: now,
        expires_at: now + (ttl as i64) * 1000,
    };
    node.mailbox_outbox
        .insert(&entry)
        .map_err(|e| format!("failed to save local outbox: {e}"))?;
    Ok(entry)
}

/// Delivers an already-durable outbox message: direct dial first, else deposit to swarm. Runs in the
/// background; failure loses nothing because the maintenance tick retries.
pub(crate) async fn deliver_mailbox(node: &Node, entry: MailboxEntry, app: &str, id: &str) {
    let wire = entry.wire;

    // Self-delivery: loopback directly without QUIC dial
    if wire.recipient == node.self_id {
        let reply = handle_final_delivery(node, wire.clone()).await;
        if serde_json::from_slice::<Value>(&reply)
            .ok()
            .and_then(|v| v.get("ok").and_then(Value::as_bool))
            .unwrap_or(false)
        {
            info!(id, "mailbox: delivered locally to self");
            node.mailbox_outbox.remove(&wire.msg_id);
            emit(&node.events, json!({ "type": "delivered", "topic": format!("mailbox:{app}:{id}") }));
            return;
        }
    }

    let Ok(payload_bytes) = serde_json::to_vec(&wire) else {
        warn!(id, "mailbox: failed to serialize wire while delivering");
        return;
    };

    if let Ok(peer) = wire.recipient.parse::<EndpointId>() {
        if send_envelope_await_ok(&node.endpoint, peer, MAILBOX_ALPN, &payload_bytes, Some(DIRECT_DIAL_TIMEOUT)).await {
            info!(id, recipient = %wire.recipient, "mailbox: delivered directly");
            // Delete only after the peer acknowledged (`await_ok`), not after the bytes were written.
            node.mailbox_outbox.remove(&wire.msg_id);
            emit(&node.events, json!({ "type": "delivered", "topic": format!("mailbox:{app}:{id}") }));
            return;
        }
    }

    // Dial failed/timed out: entry stays in the outbox for retry and is also deposited to swarm.
    store_via_swarm(node, &wire).await;
}


#[derive(Deserialize)]
pub(crate) struct MailboxSendReq {
    recipient: String,
    app: String,
    #[serde(rename = "type", alias = "msg_type")]
    msg_type: String,
    id: String,
    payload: String,
}

/// `POST /mailbox/send`: saves durably first (awaited), then spawns delivery. `persisted` distinguishes "on disk" from "just accepted".
pub(crate) async fn mailbox_send(
    State(node): State<Node>,
    Json(req): Json<MailboxSendReq>,
) -> impl IntoResponse {
    if decode_hex32(&req.recipient).is_none() {
        return bad_request("recipient bukan endpoint_id valid");
    }
    if req.app.is_empty() || req.id.is_empty() {
        return bad_request("app and id are required");
    }
    if req.payload.len() > MAX_PAYLOAD_BYTES {
        return bad_request("payload terlalu besar utk mailbox");
    }
    // Storage is awaited; delivery is spawned. Spawning everything would lose messages if the app closed within 4 s.
    let entry = match prepare_message(&node, &req.recipient, &req.app, &req.msg_type, &req.id, &req.payload).await {
        Ok(entry) => entry,
        Err(e) => {
            // Response contract deliberately not turned into 4xx: Laravel's `mailboxSend()` uses `->throw()`, which would break DMarket/DAgent paths that treat it as a no-op.
            warn!(app = %req.app, id = %req.id, error = %e, "mailbox: failed to prepare message");
            return Json(json!({ "ok": true, "persisted": false, "warning": e })).into_response();
        }
    };
    let n = node.clone();
    let (app, id) = (req.app.clone(), req.id.clone());
    tokio::spawn(async move { deliver_mailbox(&n, entry, &app, &id).await });
    Json(json!({ "ok": true, "persisted": true })).into_response()
}

pub(crate) async fn mailbox_outbox_status(State(node): State<Node>) -> impl IntoResponse {
    Json(json!({
        "count": node.mailbox_outbox.all().len(),
        "inbox_pending": node.mailbox_inbox.count(),
    }))
}

/// Limit per `GET /mailbox/inbox` pull; small because draining replays each entry through Laravel events.
const INBOX_LIST_DEFAULT: usize = 100;
const INBOX_LIST_MAX: usize = 500;

#[derive(Deserialize)]
pub(crate) struct InboxQuery {
    app: Option<String>,
    limit: Option<usize>,
}

/// `GET /mailbox/inbox`: messages landed but not yet acked; read-only until `POST /mailbox/ack`.
pub(crate) async fn mailbox_inbox_list(
    State(node): State<Node>,
    axum::extract::Query(q): axum::extract::Query<InboxQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(INBOX_LIST_DEFAULT).clamp(1, INBOX_LIST_MAX);
    let mut items = node.mailbox_inbox.list(q.app.as_deref(), limit);
    items.retain(|item| !node.is_rust_owned(&item.app, &item.msg_type));
    Json(json!({ "ok": true, "count": items.len(), "items": items }))
}

#[derive(Deserialize)]
pub(crate) struct InboxAckItem {
    app: String,
    id: String,
}

#[derive(Deserialize)]
pub(crate) struct InboxAckReq {
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    id: Option<String>,
    /// Plural form: one drain round acks many entries.
    #[serde(default)]
    items: Vec<InboxAckItem>,
}

/// `POST /mailbox/ack`: the app layer processed the message; remove it from the inbox. Does not touch
/// `SeenSet`, so ack cannot be used to replay old messages.
pub(crate) async fn mailbox_inbox_ack(
    State(node): State<Node>,
    Json(req): Json<InboxAckReq>,
) -> impl IntoResponse {
    let mut targets: Vec<(String, String)> = req
        .items
        .into_iter()
        .map(|i| (i.app, i.id))
        .collect();
    if let (Some(app), Some(id)) = (req.app, req.id) {
        targets.push((app, id));
    }
    if targets.is_empty() {
        return bad_request("app+id atau items wajib");
    }
    let removed = targets
        .iter()
        .filter(|(app, id)| node.mailbox_inbox.remove(app, id))
        .count();
    Json(json!({ "ok": true, "removed": removed })).into_response()
}

/// Tries to forward ONE message to `recipient` (periodic task); on success it is removed.
pub(crate) async fn deliver_to_recipient(node: &Node, recipient: &str, wire: &MailboxWire) -> bool {
    let Ok(peer) = recipient.parse::<EndpointId>() else {
        return false;
    };
    let Ok(payload) = serde_json::to_vec(wire) else {
        return false;
    };
    let ok = send_envelope_await_ok(&node.endpoint, peer, MAILBOX_RELAY_ALPN, &payload, None).await;
    if ok {
        node.mailbox_outbox.remove(&wire.msg_id);
        // Emit `delivered` only for our own outbox (original sender), so a queued message flips to delivered
        // on retry success. On a proxy (`wire.sender != self`) it is someone else's message; do not emit.
        if wire.sender == node.self_id {
            let mut parts = wire.msg_id.splitn(3, ':');
            let (_, app, id) = (parts.next(), parts.next(), parts.next());
            if let (Some(app), Some(id)) = (app, id) {
                emit(
                    &node.events,
                    json!({ "type": "delivered", "topic": format!("mailbox:{app}:{id}") }),
                );
            }
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use x25519_dalek::StaticSecret;

    fn tmp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("p2pd-mailbox-{name}-{}", std::process::id()))
    }

    #[test]
    fn dedupe_rejects_duplicate_app_id() {
        let mut seen = SeenSet::default();
        assert!(seen.insert_if_new("dmarket", "order-1"));
        assert!(!seen.insert_if_new("dmarket", "order-1"), "same app+id is a duplicate");
        assert!(seen.insert_if_new("dwallet", "order-1"), "different app is not a duplicate");
    }

    /// Builds a full envelope exactly like `send_mailbox`, with a payload of `payload_len`.
    fn envelope_fixture(payload_len: usize) -> (MailboxWire, StaticSecret) {
        use rand_core::OsRng;
        let sender_enc = StaticSecret::random_from_rng(OsRng);
        let recipient_enc = StaticSecret::random_from_rng(OsRng);
        let sender_id = iroh::SecretKey::generate();

        let shared_send =
            derive_shared_key(&sender_enc, &crate::crypto::public_hex(&recipient_enc)).unwrap();
        let plain = MailboxPlaintext {
            app: "dwallet".into(),
            msg_type: "transaction_intent".into(),
            id: "intent-1".into(),
            payload: "x".repeat(payload_len),
        };
        let (ciphertext, nonce) = encrypt(&shared_send, &serde_json::to_vec(&plain).unwrap());
        let mut wire = MailboxWire {
            recipient: "r".repeat(64),
            msg_id: format!("{}:dwallet:{}", sender_id.public(), plain.id),
            sender: sender_id.public().to_string(),
            sender_enc_pubkey: crate::crypto::public_hex(&sender_enc),
            ciphertext: Vec::new(),
            c64: None,
            nonce,
            signature: String::new(),
            ttl_secs: 60,
        };
        wire.signature = to_hex(&sender_id.sign(&signing_bytes(&wire, &ciphertext)).to_bytes());
        wire.set_ciphertext(ciphertext);
        (wire, recipient_enc)
    }

    #[test]
    fn envelope_encrypt_sign_roundtrip_and_tamper() {
        let (mut wire, recipient_enc) = envelope_fixture(13);
        assert!(wire.c64.is_none(), "small payloads keep the old wire");
        assert!(verify_signature(&wire).is_some(), "valid sig must pass");

        let shared_recv = derive_shared_key(&recipient_enc, &wire.sender_enc_pubkey).unwrap();
        let back: MailboxPlaintext = serde_json::from_slice(
            &decrypt(&shared_recv, &wire.ciphertext_bytes().unwrap(), &wire.nonce).unwrap(),
        )
        .unwrap();
        assert_eq!(back.app, "dwallet");
        assert_eq!(back.id, "intent-1");

        wire.ciphertext[0] ^= 0xff;
        assert!(
            verify_signature(&wire).is_none(),
            "tampered ciphertext must break sig"
        );
    }

    /// `MAX_PAYLOAD_BYTES` advertises 400 KB, but `Vec<u8>` becomes a JSON number array (~4x), so the
    /// envelope hit the read cap and payloads above ~120 KB never landed.
    #[test]
    fn largest_advertised_payload_fits_on_wire() {
        let (wire, recipient_enc) = envelope_fixture(MAX_PAYLOAD_BYTES);
        assert!(wire.c64.is_some(), "large payloads must use base64 form");
        assert!(wire.ciphertext.is_empty(), "must not send both forms");

        let envelope = serde_json::to_vec(&wire).unwrap();
        assert!(
            envelope.len() <= MAX_MAILBOX_ENVELOPE,
            "envelope of {} bytes exceeds the read cap of {} bytes; the largest advertised \
             payload would never land",
            envelope.len(),
            MAX_MAILBOX_ENVELOPE
        );

        // And it can be read back on the receiver side unchanged.
        let incoming: MailboxWire = serde_json::from_slice(&envelope).unwrap();
        let ciphertext = verify_signature(&incoming).expect("valid sig across base64 form");
        let shared_recv = derive_shared_key(&recipient_enc, &incoming.sender_enc_pubkey).unwrap();
        let back: MailboxPlaintext =
            serde_json::from_slice(&decrypt(&shared_recv, &ciphertext, &incoming.nonce).unwrap())
                .unwrap();
        assert_eq!(back.payload.len(), MAX_PAYLOAD_BYTES);
    }

    /// The old form must stay for ordinary payloads, or every message becomes unreadable to old peers.
    #[test]
    fn ordinary_payload_keeps_old_wire_form() {
        for n in [0usize, 1024, CIPHERTEXT_B64_THRESHOLD - 4096] {
            let (wire, _) = envelope_fixture(n);
            let json = serde_json::to_string(&wire).unwrap();
            assert!(wire.c64.is_none(), "payload of {n} bytes must not change form");
            assert!(!json.contains("\"c64\""), "new field must not appear on the wire");
        }
    }

    /// An old peer reads `ciphertext` as empty and must reject it cleanly (bad signature).
    #[test]
    fn envelope_without_ciphertext_rejected_cleanly() {
        let (wire, _) = envelope_fixture(MAX_PAYLOAD_BYTES);
        let mut legacy = wire.clone();
        legacy.c64 = None; // exactly what an old-version peer sees
        assert!(legacy.ciphertext_bytes().is_none());
        assert!(verify_signature(&legacy).is_none());

        // Malformed base64 is rejected, not a panic.
        let mut rusak = wire.clone();
        rusak.c64 = Some("bukan base64 !!!".into());
        assert!(verify_signature(&rusak).is_none());
    }

    #[test]
    fn outbox_roundtrip_and_sweep() {
        let dir = tmp_dir("outbox");
        let store = MailboxOutboxStore::new(dir.clone()).unwrap();
        let wire = MailboxWire {
            recipient: "a".repeat(64),
            msg_id: "s1:app:id1".into(),
            sender: "s1".into(),
            sender_enc_pubkey: "deadbeef".into(),
            ciphertext: vec![1, 2, 3],
            c64: None,
            nonce: vec![4, 5, 6],
            signature: "sig".into(),
            ttl_secs: 60,
        };
        let now = now_ms();
        store
            .insert(&MailboxEntry { wire: wire.clone(), received_at: now, expires_at: now + 60_000 })
            .unwrap();
        assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 1);
        assert_eq!(store.sweep_expired(now + 120_000), 1);
        assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn outbox_wire(msg_id: &str) -> MailboxWire {
        MailboxWire {
            recipient: "b".repeat(64),
            msg_id: msg_id.into(),
            sender: "s1".into(),
            sender_enc_pubkey: "deadbeef".into(),
            ciphertext: vec![1, 2, 3],
            c64: None,
            nonce: vec![4, 5, 6],
            signature: "sig".into(),
            ttl_secs: 60,
        }
    }

    #[test]
    fn outbox_accepts_msg_id_with_colon_and_backslash() {
        let dir = tmp_dir("outbox-name");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxOutboxStore::new(dir.clone()).unwrap();
        let now = now_ms();

        for id in ["0982709420d30f88:1795055955812", "a\\..\\b:c"] {
            let wire = outbox_wire(id);
            store
                .insert(&MailboxEntry { wire: wire.clone(), received_at: now, expires_at: now + 60_000 })
                .unwrap();
            assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 1, "id {id:?}");
            store.remove(id);
            assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 0, "id {id:?}");
        }

        // Every file stays inside the store folder, whatever the id carries.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn outbox_legacy_named_entry_still_readable_and_removable() {
        let dir = tmp_dir("outbox-legacy");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxOutboxStore::new(dir.clone()).unwrap();
        let now = now_ms();
        let wire = outbox_wire("s1-app-id1");
        let entry = MailboxEntry { wire: wire.clone(), received_at: now, expires_at: now + 60_000 };
        std::fs::write(dir.join("s1-app-id1.json"), serde_json::to_vec(&entry).unwrap()).unwrap();

        assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 1);
        store.remove("s1-app-id1");
        assert_eq!(store.list_pending_for_recipient(&wire.recipient).len(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn inbox_entry(app: &str, id: &str, received_at: i64) -> MailboxInboxEntry {
        MailboxInboxEntry {
            app: app.into(),
            msg_type: "message".into(),
            id: id.into(),
            payload: "{}".into(),
            sender: "s1".into(),
            received_at,
            expires_at: received_at + 60_000,
        }
    }

    #[test]
    fn inbox_roundtrip_ack_and_sweep() {
        let dir = tmp_dir("inbox-roundtrip");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();

        store.insert(&inbox_entry("dmarket", "order-1", now)).unwrap();
        store.insert(&inbox_entry("dmarket", "order-2", now + 10)).unwrap();
        store.insert(&inbox_entry("dchat", "msg-1", now + 20)).unwrap();

        // Oldest first: draining replays in arrival order.
        let all = store.list(None, 100);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "order-1");
        assert_eq!(all[2].id, "msg-1");

        assert_eq!(store.list(Some("dmarket"), 100).len(), 2, "filter app");
        assert_eq!(store.list(None, 2).len(), 2, "limit is honored");

        assert!(store.remove("dmarket", "order-1"), "ack removes the entry");
        assert!(!store.remove("dmarket", "order-1"), "second ack finds nothing");
        assert_eq!(store.count(), 2);

        assert_eq!(store.sweep_expired(now + 120_000), 2);
        assert_eq!(store.count(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_same_app_id_overwrites_not_duplicates() {
        let dir = tmp_dir("inbox-dup");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();
        store.insert(&inbox_entry("dmarket", "order-1", now)).unwrap();
        store.insert(&inbox_entry("dmarket", "order-1", now + 5)).unwrap();
        assert_eq!(store.count(), 1, "same (app,id) = one file");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_hostile_app_and_id_stay_inside_dir() {
        let dir = tmp_dir("inbox-traversal");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        // `app`/`id` come from the sender's plaintext and must not touch the path as-is.
        store
            .insert(&inbox_entry("../../etc", "../../../passwd", now_ms()))
            .unwrap();
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "still one file INSIDE the inbox dir");
        let name = files[0].file_name().into_string().unwrap();
        assert!(!name.contains(".."), "file name carries no traversal: {name}");
        // The real identity stays intact inside the JSON, so ack can still find it.
        assert_eq!(store.list(None, 10)[0].id, "../../../passwd");
        assert!(store.remove("../../etc", "../../../passwd"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn seen_contains_reads_without_marking() {
        // `handle_final_delivery` uses this to defer marking until the bytes are on disk.
        let mut seen = SeenSet::default();
        assert!(!seen.contains("dmarket", "order-1"));
        assert!(!seen.contains("dmarket", "order-1"), "reading must not mark");
        assert!(seen.insert_if_new("dmarket", "order-1"));
        assert!(seen.contains("dmarket", "order-1"));
    }

    #[test]
    fn inbox_first_arrival_wins_not_overwritten_by_other_sender() {
        // `SeenSet` holds only 4096 entries; an unclaimed message must not be silently replaced by another sender.
        let dir = tmp_dir("inbox-no-overwrite");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();
        let mut original = inbox_entry("dmarket", "order-1", now);
        original.sender = "a".repeat(64);
        original.payload = "original".into();
        store.insert(&original).unwrap();

        let mut penyusup = inbox_entry("dmarket", "order-1", now + 5);
        penyusup.sender = "b".repeat(64);
        penyusup.payload = "palsu".into();
        store.insert(&penyusup).unwrap();

        let items = store.list(None, 10);
        assert_eq!(items.len(), 1, "still one entry");
        assert_eq!(items[0].payload, "original", "first arrival wins");
        // Ack only knows (app,id); the sender prefix must not make it unreachable.
        assert!(store.remove("dmarket", "order-1"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_per_sender_share_limits_one_peer() {
        let dir = tmp_dir("inbox-quota");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let sender_hex = "c".repeat(64);
        let other = "d".repeat(64);

        assert!(store.has_room(&sender_hex, 1024), "empty inbox = fits");
        assert!(
            !store.has_room(&sender_hex, DEFAULT_MAX_INBOX_PER_SENDER_BYTES + 1),
            "a message over the per-sender share is rejected even with global room left"
        );

        // Fill one sender's share, then prove another sender still fits: a malicious peer cannot lock out others.
        let mut n = 0;
        while store.has_room(&sender_hex, 300_000) && n < 40 {
            let mut e = inbox_entry("dmarket", &format!("id-{n}"), now_ms() + n as i64);
            e.sender = sender_hex.clone();
            e.payload = "x".repeat(300_000);
            store.insert(&e).unwrap();
            n += 1;
        }
        assert!(n > 0 && n < 40, "per-sender quota must bind (n={n})");
        assert!(!store.has_room(&sender_hex, 300_000), "that sender is already full");
        assert!(store.has_room(&other, 300_000), "other senders still fit");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_sweeps_orphan_tmp() {
        let dir = tmp_dir("inbox-tmp");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let tmp = dir.join("sisa.tmp");
        std::fs::write(&tmp, b"x").unwrap();
        // Freshly created = not orphaned (may be an in-flight write).
        store.sweep_expired(now_ms());
        assert!(tmp.exists(), "fresh .tmp must not be touched");
        // And it does not count toward anyone's quota.
        assert_eq!(store.count(), 0, "count covers .json only");
        std::fs::remove_dir_all(&dir).ok();
    }
}
