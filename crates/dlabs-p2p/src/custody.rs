//! Custody pipe: deposits blob bytes with up to 3 other contacts so files arrive even if the sender never returns.
//! Bytes in the store are always ciphertext (sender-recipient ECDH, per-chunk ChaCha20-Poly1305); the custodian still sees who/size/time/`blob_id`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::{extract::State, response::IntoResponse, Json};
use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{info, warn};

use crate::crypto::{decrypt, encrypt};
use crate::state::Node;
use crate::util::{emit, now_ms, to_hex};

/// Deposit ALPN (sender to custodian); gate: `remote_id == header.sender` and sender is a known contact.
pub(crate) const CUSTODY_STORE_ALPN: &[u8] = b"dlabsos/p2p/blob-custody/0";
/// Deliver ALPN (custodian to recipient); `remote_id != header.sender` is normal here, so the original sender's signature is verified instead. Do not unify with the deposit gate.
pub(crate) const CUSTODY_DELIVER_ALPN: &[u8] = b"dlabsos/p2p/blob-custody-deliver/0";

/// Plaintext chunk per frame, same as `blob::CHUNK`.
pub(crate) const CHUNK: usize = 256 * 1024;
/// Max wire frame length, validated before allocating the buffer.
pub(crate) const MAX_CUSTODY_FRAME: usize = CHUNK + 64;
/// Max ciphertext: `MAX_BLOB` plus AEAD overhead (16 tag + 12 nonce + 4 len per frame).
pub(crate) const MAX_CUSTODY_CIPHERTEXT: u64 = crate::blob::MAX_BLOB as u64 + 1024 * 1024;
/// Max signed JSON header length.
pub(crate) const MAX_CUSTODY_HEADER: usize = 64 * 1024;
/// Custody store disk cap, tunable via env `P2P_CUSTODY_MAX_BYTES` (not `config.json`, which is rewritten on boot).
pub(crate) const DEFAULT_MAX_CUSTODY_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Per-sender byte quota.
pub(crate) const MAX_CUSTODY_PER_SENDER_BYTES: u64 = 256 * 1024 * 1024;
/// Deposit count quota per (sender, recipient) pair.
pub(crate) const MAX_CUSTODY_PER_PAIR: usize = 10;
/// Max and default TTL, same as mailbox (7 days).
pub(crate) const MAX_CUSTODY_TTL_SECS: u64 = 7 * 24 * 3600;
/// Custodians per file, same as mailbox `MAX_PROXIES_PER_MESSAGE`.
pub(crate) const MAX_CUSTODIANS: usize = 3;
/// Cap for local entries, which are LRU-immune; separate so they cannot cause evict churn of others' deposits.
pub(crate) const MAX_LOCAL_CUSTODY_BYTES: u64 = 512 * 1024 * 1024;
/// Idle timeout for a single wire read/write.
const CUSTODY_IO_TIMEOUT: Duration = Duration::from_secs(30);
/// Total cap for one transfer (64MB in 900s is about 73 KB/s).
const CUSTODY_STREAM_TIMEOUT: Duration = Duration::from_secs(900);
/// Backoff map size limit; recipients can be any endpoint chosen by the sender.
const MAX_BACKOFF_ENTRIES: usize = 512;
/// Clock skew tolerance for `issued_at`; far-future timestamps are rejected too.
const CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;
/// Backoff cap for reachable recipients, which are still backed off so refusers cannot monopolize tick slots.
const REACHABLE_BACKOFF_CAP_MS: i64 = 5 * 60 * 1000;

/// Offer reply before bytes flow; `BUSY` stops concurrent custodians streaming 64MB to the same recipient.
pub(crate) const OFFER_SEND: u8 = b'1';
pub(crate) const OFFER_HAVE: u8 = b'0';
pub(crate) const OFFER_BUSY: u8 = b'2';

pub(crate) fn max_custody_total_bytes() -> u64 {
    std::env::var("P2P_CUSTODY_MAX_BYTES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_CUSTODY_TOTAL_BYTES)
}

// wire

/// Part signed by the sender; `ct_sha256` is here so the custodian verifies before bytes flow.
/// File name and mime are not here: they are sealed in `sealed` so the custodian cannot read them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct CustodyHeader {
    /// sha256 of the plaintext; the blob id used system-wide (`incoming/{blob_id}`).
    pub(crate) blob_id: String,
    pub(crate) recipient: String,
    pub(crate) sender: String,
    pub(crate) sender_enc_pubkey: String,
    /// Hex-encoded `{name, mime}` encrypted for the recipient; hex because serde_json writes `Vec<u8>` as a number array.
    #[serde(default)]
    pub(crate) sealed: String,
    #[serde(default)]
    pub(crate) sealed_nonce: String,
    /// Plaintext size.
    pub(crate) size: u64,
    /// Ciphertext size including framing; used for pre-flight quota.
    pub(crate) ct_size: u64,
    pub(crate) ct_sha256: String,
    pub(crate) ttl_secs: u64,
    /// Creation time (ms); signed so an ex-custodian cannot replay an old bundle.
    #[serde(default)]
    pub(crate) issued_at: i64,
    pub(crate) signature: String,
}

/// Contents of `sealed`; readable only by the recipient.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub(crate) struct CustodySealed {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) mime: String,
}

/// Max sealed name/mime length; both come from the caller's query string.
pub(crate) const MAX_NAME_LEN: usize = 512;
pub(crate) const MAX_MIME_LEN: usize = 128;

pub(crate) fn seal_meta(shared: &[u8; 32], name: &str, mime: &str) -> Result<(String, String)> {
    let meta = CustodySealed {
        name: name.chars().take(MAX_NAME_LEN).collect(),
        mime: mime.chars().take(MAX_MIME_LEN).collect(),
    };
    let (ct, nonce) = encrypt(shared, &serde_json::to_vec(&meta)?);
    anyhow::ensure!(!ct.is_empty(), "failed to seal metadata");
    Ok((to_hex(&ct), to_hex(&nonce)))
}

pub(crate) fn open_meta(shared: &[u8; 32], h: &CustodyHeader) -> CustodySealed {
    // Corrupt/absent metadata is not a reason to drop the file; fall back to empty name, octet-stream mime.
    let Some(ct) = crate::util::from_hex(&h.sealed) else {
        return CustodySealed::default();
    };
    let Some(nonce) = crate::util::from_hex(&h.sealed_nonce) else {
        return CustodySealed::default();
    };
    decrypt(shared, &ct, &nonce)
        .and_then(|b| serde_json::from_slice::<CustodySealed>(&b).ok())
        .unwrap_or_default()
}

/// One deposit on disk; the `.json` is the commit marker, a `.bin` without it is ignored by the loader.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CustodyEntry {
    pub(crate) header: CustodyHeader,
    pub(crate) received_at: i64,
    pub(crate) expires_at: i64,
    /// Replicas delivered so far; only meaningful on `local` entries.
    #[serde(default)]
    pub(crate) replicas: u32,
    /// `true` = the sender's own entry (replication source; also pushes bytes to the recipient when online).
    #[serde(default)]
    pub(crate) local: bool,
}

pub(crate) fn custody_signing_bytes(h: &CustodyHeader) -> Vec<u8> {
    let mut v = Vec::with_capacity(512);
    for field in [
        h.blob_id.as_str(),
        h.recipient.as_str(),
        h.sender.as_str(),
        h.sender_enc_pubkey.as_str(),
        h.ct_sha256.as_str(),
    ] {
        v.extend_from_slice(field.as_bytes());
        v.push(0);
    }
    // Length-prefixed, not 0-separated: with a separator, adjacent fields could be re-split to identical signed bytes and the seal stripped.
    v.extend_from_slice(&(h.sealed.len() as u64).to_le_bytes());
    v.extend_from_slice(h.sealed.as_bytes());
    v.extend_from_slice(&(h.sealed_nonce.len() as u64).to_le_bytes());
    v.extend_from_slice(h.sealed_nonce.as_bytes());
    v.extend_from_slice(&h.size.to_le_bytes());
    v.extend_from_slice(&h.ct_size.to_le_bytes());
    v.extend_from_slice(&h.ttl_secs.to_le_bytes());
    v.extend_from_slice(&h.issued_at.to_le_bytes());
    v
}

/// Deposit time gate, one function shared by both sides and the tests.
pub(crate) fn custody_time_valid(issued_at: i64, ttl_secs: u64, now: i64) -> bool {
    let ttl = ttl_secs.min(MAX_CUSTODY_TTL_SECS);
    issued_at > 0
        && issued_at <= now + CLOCK_SKEW_MS
        && now - issued_at <= (ttl as i64) * 1000
}

pub(crate) fn verify_custody_signature(h: &CustodyHeader) -> bool {
    crate::util::verify_ed25519(&h.sender, &h.signature, &custody_signing_bytes(h))
}

/// Deposit identity derived from (sender, recipient, blob_id) only, so it is the same on all custodians and resends dedupe.
pub(crate) fn custody_id_of(sender: &str, recipient: &str, blob_id: &str) -> String {
    let mut h = Sha256::new();
    h.update(sender.as_bytes());
    h.update([0u8]);
    h.update(recipient.as_bytes());
    h.update([0u8]);
    h.update(blob_id.as_bytes());
    to_hex(h.finalize().as_slice())
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

// codec
// Per-chunk framing: [u32 LE frame_len][nonce 12][ciphertext]; stream ends at EOF.
// Reordered/dropped chunks are caught one layer up: decrypted plaintext sha256 must equal blob_id.

const NONCE_LEN: usize = 12;

/// Encrypts `src` to `dst`; returns `(plain_size, ct_size, ct_sha256, plain_sha256)`. Generic over async IO so it is testable offline.
pub(crate) async fn encrypt_stream<R, W>(
    shared: &[u8; 32],
    src: &mut R,
    dst: &mut W,
) -> Result<(u64, u64, String, String)>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; CHUNK];
    let mut plain_size: u64 = 0;
    let mut ct_size: u64 = 0;
    let mut ct_hash = Sha256::new();
    let mut plain_hash = Sha256::new();

    loop {
        let n = src.read(&mut buf).await.context("read source")?;
        if n == 0 {
            break;
        }
        plain_hash.update(&buf[..n]);
        plain_size += n as u64;

        let (ct, nonce) = encrypt(shared, &buf[..n]);
        anyhow::ensure!(!ct.is_empty(), "chunk encryption failed");
        let frame_len = (nonce.len() + ct.len()) as u32;
        let len_prefix = frame_len.to_le_bytes();

        dst.write_all(&len_prefix).await.context("write len")?;
        dst.write_all(&nonce).await.context("write nonce")?;
        dst.write_all(&ct).await.context("write ciphertext")?;

        ct_hash.update(len_prefix);
        ct_hash.update(&nonce);
        ct_hash.update(&ct);
        ct_size += 4 + frame_len as u64;
    }
    dst.flush().await.context("flush destination")?;

    Ok((
        plain_size,
        ct_size,
        to_hex(ct_hash.finalize().as_slice()),
        to_hex(plain_hash.finalize().as_slice()),
    ))
}

/// Decrypts `src` to `dst`; returns `(plain_size, plain_sha256)`. Caller must compare `plain_sha256` with `blob_id`.
pub(crate) async fn decrypt_stream<R, W>(
    shared: &[u8; 32],
    src: &mut R,
    dst: &mut W,
    max_ct_bytes: u64,
) -> Result<(u64, String)>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut plain_size: u64 = 0;
    let mut ct_size: u64 = 0;
    let mut plain_hash = Sha256::new();
    let mut len_buf = [0u8; 4];

    loop {
        match src.read_exact(&mut len_buf).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e).context("read frame len"),
        }
        let frame_len = u32::from_le_bytes(len_buf) as usize;
        anyhow::ensure!(
            frame_len > NONCE_LEN && frame_len <= MAX_CUSTODY_FRAME,
            "implausible frame_len: {frame_len}"
        );
        ct_size += 4 + frame_len as u64;
        anyhow::ensure!(ct_size <= max_ct_bytes, "ciphertext exceeds limit");

        let mut frame = vec![0u8; frame_len];
        src.read_exact(&mut frame).await.context("read frame")?;
        let (nonce, ct) = frame.split_at(NONCE_LEN);
        let plain = decrypt(shared, ct, nonce).context("frame decryption failed (tampered/wrong key)")?;

        plain_hash.update(&plain);
        plain_size += plain.len() as u64;
        dst.write_all(&plain).await.context("write plaintext")?;
    }
    dst.flush().await.context("flush destination")?;

    Ok((plain_size, to_hex(plain_hash.finalize().as_slice())))
}

// store

pub(crate) struct CustodyStore {
    dir: PathBuf,
}

impl CustodyStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("create custody dir {dir:?}"))?;
        Ok(Self { dir })
    }

    /// `custody_id` is always sha256 hex, which also rejects path traversal.
    pub(crate) fn meta_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.json")))
    }
    pub(crate) fn bin_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.bin")))
    }
    /// Explicit tmp name: `util::atomic_write` forces `.tmp`, so `{id}.bin` and `{id}.json` would clobber each other.
    pub(crate) fn part_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.bin.part")))
    }

    /// Commit: write meta after `.bin` is renamed, so half-done entries are never visible to the loader.
    pub(crate) fn commit(&self, id: &str, entry: &CustodyEntry) -> Result<()> {
        let path = self.meta_path(id).context("invalid custody_id")?;
        let tmp = self.dir.join(format!("{id}.json.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(entry)?).context("write custody meta")?;
        std::fs::rename(&tmp, &path).context("rename custody meta")?;
        Ok(())
    }

    pub(crate) fn get(&self, id: &str) -> Option<CustodyEntry> {
        let path = self.meta_path(id)?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    pub(crate) fn remove(&self, id: &str) {
        if let Some(p) = self.meta_path(id) {
            let _ = std::fs::remove_file(p);
        }
        if let Some(p) = self.bin_path(id) {
            let _ = std::fs::remove_file(p);
        }
        if let Some(p) = self.part_path(id) {
            let _ = std::fs::remove_file(p);
        }
    }

    /// One `read_dir` for the whole store; never call per contact.
    pub(crate) fn all(&self) -> Vec<(String, CustodyEntry)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if !is_hex64(&id) {
                continue;
            }
            let Some(bin) = self.bin_path(&id) else { continue };
            if !bin.is_file() {
                continue; // meta without bytes is a failed leftover; skip and let it be swept
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let Ok(entry) = serde_json::from_slice::<CustodyEntry>(&bytes) else {
                continue;
            };
            out.push((id, entry));
        }
        out
    }

    pub(crate) fn index_by_recipient(&self) -> BTreeMap<String, Vec<(String, CustodyEntry)>> {
        let mut map: BTreeMap<String, Vec<(String, CustodyEntry)>> = BTreeMap::new();
        for (id, entry) in self.all() {
            map.entry(entry.header.recipient.clone())
                .or_default()
                .push((id, entry));
        }
        map
    }

    pub(crate) fn bytes_for_sender(&self, sender: &str) -> u64 {
        self.all()
            .into_iter()
            .filter(|(_, e)| e.header.sender == sender && !e.local)
            .map(|(_, e)| e.header.ct_size)
            .sum()
    }

    pub(crate) fn count_for_pair(&self, sender: &str, recipient: &str) -> usize {
        self.all()
            .into_iter()
            .filter(|(_, e)| {
                !e.local && e.header.sender == sender && e.header.recipient == recipient
            })
            .count()
    }

    /// Includes the in-progress `.part`, so concurrent transfers cannot exceed the cap.
    pub(crate) fn total_disk_bytes(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    pub(crate) fn status(&self) -> (usize, u64) {
        (self.all().len(), self.total_disk_bytes())
    }

    /// `skip` is the live in-flight set, checked right before each deletion rather than snapshotted.
    pub(crate) fn sweep_expired(&self, now: i64, skip: &InflightSet) -> usize {
        let mut n = 0;
        for (id, entry) in self.all() {
            if entry.expires_at >= now || lock_set(skip).contains(&id) {
                continue;
            }
            self.remove(&id);
            n += 1;
        }
        n
    }

    pub(crate) fn evict_lru_until_under(&self, cap: u64, skip: &InflightSet) {
        let mut total = self.total_disk_bytes();
        if total <= cap {
            return;
        }
        let mut items = self.all();
        items.sort_by_key(|(_, e)| e.received_at);
        for (id, entry) in items {
            if total <= cap {
                break;
            }
            if entry.local || lock_set(skip).contains(&id) {
                continue; // sender's local entry is a replication source, not others' load
            }
            let size = entry.header.ct_size + 1024; // + estimated meta
            self.remove(&id);
            total = total.saturating_sub(size);
        }
    }

    /// Sweeps orphan `.part` files older than `max_age_ms`.
    pub(crate) fn sweep_stale_parts(&self, now: i64, max_age_ms: i64) -> usize {
        let mut n = 0;
        for e in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("part") {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let age = file_age_ms(&meta, now);
            if age > max_age_ms {
                let _ = std::fs::remove_file(&path);
                n += 1;
            }
        }
        n
    }
}

pub(crate) fn file_age_ms(meta: &std::fs::Metadata, now: i64) -> i64 {
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    now - modified
}

// custodian selection and delivery targets (pure functions, tested offline)

/// Custodian candidates: our contacts minus self and recipient, up to `cap`.
pub(crate) fn pick_custodians(
    contacts: &[String],
    self_id: &str,
    recipient: &str,
    cap: usize,
) -> Vec<String> {
    contacts
        .iter()
        .filter(|id| id.as_str() != self_id && id.as_str() != recipient)
        .take(cap)
        .cloned()
        .collect()
}

/// Per-recipient dial backoff: 60s, doubling, capped at 6 hours.
pub(crate) fn backoff_delay_ms(attempts: u32) -> i64 {
    const BASE_MS: i64 = 60_000;
    const CAP_MS: i64 = 6 * 3600 * 1000;
    BASE_MS.saturating_mul(1i64 << attempts.min(9)).min(CAP_MS)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeliveryCandidate {
    pub(crate) custody_id: String,
    pub(crate) recipient: String,
}

/// Picks deposits worth delivering this tick.
/// `reachable` = free liveness signals; `dead` = recipients proven dead; absent from both = still tried (fail-open); `backoff` = `recipient -> (next_attempt_ms, attempts)`.
pub(crate) fn deliverable_targets(
    index: &BTreeMap<String, Vec<(String, CustodyEntry)>>,
    reachable: &HashSet<String>,
    dead: &HashSet<String>,
    backoff: &HashMap<String, (i64, u32)>,
    now: i64,
    cap: usize,
) -> Vec<DeliveryCandidate> {
    let mut hot: Vec<DeliveryCandidate> = Vec::new();
    let mut cold: Vec<DeliveryCandidate> = Vec::new();

    for (recipient, entries) in index {
        if entries.is_empty() {
            continue;
        }
        let is_reachable = reachable.contains(recipient);
        if !is_reachable && dead.contains(recipient) {
            continue;
        }
        // Reachable recipients are backed off too (shorter ladder); skipping them starves slots when two online recipients keep answering BUSY.
        if let Some((next_at, attempts)) = backoff.get(recipient) {
            let effective_next = if is_reachable {
                let full = backoff_delay_ms(*attempts);
                *next_at - full + full.min(REACHABLE_BACKOFF_CAP_MS)
            } else {
                *next_at
            };
            if effective_next > now {
                continue;
            }
        }
        // One deposit per recipient per tick, rotated by time rather than `entries[0]`, so a perpetually BUSY deposit cannot block the others.
        let rotation = if now > 0 { now as usize } else { 0 };
        let (custody_id, _) = &entries[(rotation / 90_000) % entries.len()];
        let cand = DeliveryCandidate {
            custody_id: custody_id.clone(),
            recipient: recipient.clone(),
        };
        if is_reachable {
            hot.push(cand);
        } else {
            cold.push(cand);
        }
    }

    // Rotate between recipients too: `index` is a BTreeMap, so the first eligible ones would always take the `cap` slots.
    let step = if now > 0 { (now as usize) / 90_000 } else { 0 };
    if !hot.is_empty() {
        let k = step % hot.len();
        hot.rotate_left(k);
    }
    if !cold.is_empty() {
        let k = step % cold.len();
        cold.rotate_left(k);
    }
    // Reserved slots for `cold` (offline recipients, the reason this feature exists) instead of queueing behind `hot`.
    if cap == 0 {
        return Vec::new();
    }
    let mut out: Vec<DeliveryCandidate> = Vec::new();
    // If `CUSTODY_DELIVER_PER_TICK` drops to 1, the `cap > 1` condition flips and cold never gets a slot.
    if !cold.is_empty() && cap > 1 {
        hot.truncate(cap - 1);
    }
    out.append(&mut hot);
    for c in cold {
        if out.len() >= cap {
            break;
        }
        out.push(c);
    }
    out.truncate(cap);
    out
}


/// RAII reservation; `Drop` releases the key when a transfer task is cancelled mid-way.
pub(crate) struct InflightGuard {
    set: std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
    key: String,
}

impl InflightGuard {
    /// `None` = key already held by someone else (busy, not an error).
    pub(crate) fn try_acquire(
        set: &std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
        key: &str,
    ) -> Option<Self> {
        let mut guard = lock_set(set);
        if !guard.insert(key.to_string()) {
            return None;
        }
        Some(Self {
            set: set.clone(),
            key: key.to_string(),
        })
    }
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        lock_set(&self.set).remove(&self.key);
    }
}

/// In-flight set shared with `spawn_blocking` as-is (not a snapshot) so sweep reads current state.
pub(crate) type InflightSet = std::sync::Arc<std::sync::Mutex<HashSet<String>>>;

/// A poisoned mutex must not disable the feature silently; `into_inner` recovers the contents as-is.
fn lock_set(
    set: &std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
) -> std::sync::MutexGuard<'_, HashSet<String>> {
    set.lock().unwrap_or_else(|e| e.into_inner())
}


/// Quota reservation raised before answering "send" and released by `Drop`; counting only committed entries lets N concurrent streams all pass.
#[derive(Default)]
pub(crate) struct CustodyReservations {
    total: u64,
    per_sender: HashMap<String, u64>,
}

pub(crate) struct ReservationGuard {
    reservations: std::sync::Arc<std::sync::Mutex<CustodyReservations>>,
    sender: String,
    bytes: u64,
}

impl ReservationGuard {
    /// `None` = would exceed the cap if added (committed + reserved + bytes).
    pub(crate) fn try_reserve(
        reservations: &std::sync::Arc<std::sync::Mutex<CustodyReservations>>,
        sender: &str,
        bytes: u64,
        committed_total: u64,
        committed_sender: u64,
        cap_total: u64,
    ) -> Option<Self> {
        let mut r = reservations.lock().unwrap_or_else(|e| e.into_inner());
        let reserved_sender = r.per_sender.get(sender).copied().unwrap_or(0);
        // `saturating_add`, not `+`: release profile has no `overflow-checks`, so wrapping would yield a small total and pass.
        if committed_total.saturating_add(r.total).saturating_add(bytes) > cap_total
            || committed_sender
                .saturating_add(reserved_sender)
                .saturating_add(bytes)
                > MAX_CUSTODY_PER_SENDER_BYTES
        {
            return None;
        }
        r.total += bytes;
        *r.per_sender.entry(sender.to_string()).or_insert(0) += bytes;
        Some(Self {
            reservations: reservations.clone(),
            sender: sender.to_string(),
            bytes,
        })
    }
}

impl Drop for ReservationGuard {
    fn drop(&mut self) {
        let mut r = self.reservations.lock().unwrap_or_else(|e| e.into_inner());
        r.total = r.total.saturating_sub(self.bytes);
        if let Some(v) = r.per_sender.get_mut(&self.sender) {
            *v = v.saturating_sub(self.bytes);
            if *v == 0 {
                r.per_sender.remove(&self.sender);
            }
        }
    }
}


async fn recv_exact(recv: &mut iroh::endpoint::RecvStream, buf: &mut [u8]) -> Result<()> {
    tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read_exact(buf))
        .await
        .context("read: peer idle past limit")??;
    Ok(())
}

async fn send_all(send: &mut iroh::endpoint::SendStream, buf: &[u8]) -> Result<()> {
    tokio::time::timeout(CUSTODY_IO_TIMEOUT, send.write_all(buf))
        .await
        .context("write: peer stopped reading past limit")??;
    Ok(())
}

async fn recv_to_end(recv: &mut iroh::endpoint::RecvStream, max: usize) -> Result<Vec<u8>> {
    Ok(tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read_to_end(max))
        .await
        .context("read reply: timeout")??)
}


const CUSTODY_DIAL_TIMEOUT: Duration = Duration::from_secs(15);

/// Called from the `queued` path of `send_blob`; best-effort: failures must not change the caller's HTTP reply (file stays pullable via `BLOB_PULL_ALPN`).
pub(crate) fn spawn_replication(node: Node, recipient: String, blob_id: String, name: String, mime: String) {
    tokio::spawn(async move {
        match prepare_local_entry(&node, &recipient, &blob_id, &name, &mime).await {
            Ok((custody_id, entry)) => {
                let n = push_to_custodians(&node, &custody_id, &entry).await;
                info!(blob_id = %blob_id, recipient = %recipient, replicas = n, "custody: replication done");
            }
            Err(e) => warn!(blob_id = %blob_id, recipient = %recipient, error = %e, "custody: failed to prepare deposit"),
        }
    });
}

/// Encrypts the local `incoming/{blob_id}` copy to `custody/{custody_id}.bin` plus signed meta.
/// The sender keeps its own `local: true` entry as a re-replication source and so it pushes bytes itself when the recipient comes online.
pub(crate) async fn prepare_local_entry(
    node: &Node,
    recipient: &str,
    blob_id: &str,
    name: &str,
    mime: &str,
) -> Result<(String, CustodyEntry)> {
    anyhow::ensure!(is_hex64(blob_id), "invalid blob_id");
    anyhow::ensure!(is_hex64(recipient), "recipient is not a valid endpoint_id");
    anyhow::ensure!(recipient != node.self_id, "recipient must not be self");

    let custody_id = custody_id_of(&node.self_id, recipient, blob_id);
    if let Some(entry) = node.custody.get(&custody_id) {
        return Ok((custody_id, entry)); // already prepared; do not re-encrypt
    }

    // Take enc_pubkey and release the guard before heavy work (custody.rs lock rule).
    let recipient_enc_pubkey = {
        let mut store = node.contacts.lock().await;
        store.enc_pubkey_of(recipient)
    };
    // No enc_pubkey = contact not synced yet; not a send failure, file falls back to the pull path.
    let recipient_enc_pubkey = recipient_enc_pubkey.context("recipient has no enc_pubkey yet")?;
    let shared = crate::crypto::derive_shared_key(&node.enc_secret, &recipient_enc_pubkey)
        .context("invalid recipient enc_pubkey")?;

    let _guard = InflightGuard::try_acquire(&node.custody_inflight, &custody_id)
        .context("this deposit is being prepared by another task")?;

    // Local entries are LRU-immune, so they need their own cap or large sends to offline contacts fill the disk and churn others' deposits.
    let store = node.custody.clone();
    // A failed check must reject, not fall back to 0, or the cap always passes when the system is unhealthy.
    let local_bytes = tokio::task::spawn_blocking(move || {
        store
            .all()
            .into_iter()
            .filter(|(_, e)| e.local)
            .map(|(_, e)| e.header.ct_size)
            .sum::<u64>()
    })
    .await
    .map_err(|_| anyhow::anyhow!("local cap check failed"))?;
    anyhow::ensure!(
        local_bytes < MAX_LOCAL_CUSTODY_BYTES,
        "local custody cap full ({local_bytes} bytes); file can still be pulled"
    );

    let src_path = node.incoming_dir.join(blob_id);
    // Touch the blob so one being replicated does not sink to the bottom of the LRU queue.
    crate::blob_store::note_access(&node.blob_atime, blob_id, now_ms());
    let part_path = node.custody.part_path(&custody_id).context("invalid custody_id")?;
    let bin_path = node.custody.bin_path(&custody_id).context("invalid custody_id")?;

    let mut src = tokio::fs::File::open(&src_path)
        .await
        .with_context(|| format!("open local copy {src_path:?}"))?;
    let mut dst = tokio::fs::File::create(&part_path).await.context("buat .part")?;
    let encoded = encrypt_stream(&shared, &mut src, &mut dst).await;
    dst.sync_all().await.ok();
    drop(dst);
    // Clean up `.part` on the failure path too, or it counts toward quota until the hourly sweep.
    let (size, ct_size, ct_sha256, plain_sha256) = match encoded {
        Ok(v) => v,
        Err(e) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(e);
        }
    };

    if plain_sha256 != blob_id || ct_size > MAX_CUSTODY_CIPHERTEXT {
        let _ = tokio::fs::remove_file(&part_path).await;
        anyhow::bail!("local copy does not match blob_id or ciphertext exceeds limit");
    }
    tokio::fs::rename(&part_path, &bin_path).await.context("rename .part → .bin")?;

    let (sealed, sealed_nonce) = seal_meta(&shared, name, mime)?;
    let now = now_ms();
    let mut header = CustodyHeader {
        blob_id: blob_id.to_string(),
        recipient: recipient.to_string(),
        sender: node.self_id.clone(),
        sender_enc_pubkey: node.self_enc_pubkey.clone(),
        sealed,
        sealed_nonce,
        size,
        ct_size,
        ct_sha256,
        ttl_secs: MAX_CUSTODY_TTL_SECS,
        issued_at: now,
        signature: String::new(),
    };
    header.signature = to_hex(
        &node
            .endpoint
            .secret_key()
            .sign(&custody_signing_bytes(&header))
            .to_bytes(),
    );

    let entry = CustodyEntry {
        header,
        received_at: now,
        expires_at: now + (MAX_CUSTODY_TTL_SECS as i64) * 1000,
        replicas: 0,
        local: true,
    };
    node.custody.commit(&custody_id, &entry)?;
    Ok((custody_id, entry))
}

/// Deposits with up to 3 contacts sequentially (not parallel) to cap RAM at ~256KB; returns the number of custodians that accepted.
pub(crate) async fn push_to_custodians(node: &Node, custody_id: &str, entry: &CustodyEntry) -> u32 {
    let contact_ids: Vec<String> = {
        let mut store = node.contacts.lock().await;
        store
            .list()
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.endpoint_id)
            .collect()
    };
    let candidates = pick_custodians(
        &contact_ids,
        &node.self_id,
        &entry.header.recipient,
        MAX_CUSTODIANS,
    );
    if candidates.is_empty() {
        warn!(custody_id = %custody_id, "custody: no custodian candidates (no contacts)");
        return 0;
    }

    // Guard held during replication so concurrent sweep/evict cannot drop the entry and `commit` resurrect it as an orphan `.json`.
    let Some(_guard) = InflightGuard::try_acquire(&node.custody_inflight, custody_id) else {
        return 0;
    };

    let mut stored = 0u32;
    for candidate in candidates {
        let Ok(peer) = candidate.parse::<EndpointId>() else {
            continue;
        };
        // Overall per-custodian timeout: `push_to_custodians` runs inline in the tick, so a silent contact would freeze all custody tasks.
        match tokio::time::timeout(
            CUSTODY_STREAM_TIMEOUT,
            push_one(node, peer, custody_id, entry),
        )
        .await
        {
            Ok(Ok(true)) => stored += 1,
            Ok(Ok(false)) => info!(custodian = %candidate, custody_id = %custody_id, "custody: custodian refused"),
            Ok(Err(e)) => info!(custodian = %candidate, error = %e, "custody: custodian unreachable"),
            Err(_) => warn!(custodian = %candidate, "custody: custodian timed out, released"),
        }
    }

    if stored > 0 {
        // Do not commit if the bytes are gone (e.g. TTL expired and swept mid-send); that creates an orphan `.json`.
        let bin_exists = node
            .custody
            .bin_path(custody_id)
            .map(|p| p.is_file())
            .unwrap_or(false);
        if bin_exists {
            let mut updated = entry.clone();
            updated.replicas = stored;
            let _ = node.custody.commit(custody_id, &updated);
        }
    } else {
        warn!(custody_id = %custody_id, "custody: zero custodians; will retry next tick");
    }
    stored
}

async fn push_one(
    node: &Node,
    peer: EndpointId,
    custody_id: &str,
    entry: &CustodyEntry,
) -> Result<bool> {
    let conn = tokio::time::timeout(
        CUSTODY_DIAL_TIMEOUT,
        node.endpoint.connect(peer, CUSTODY_STORE_ALPN),
    )
    .await
    .context("dial timeout")??;
    let (mut send, mut recv) = tokio::time::timeout(CUSTODY_DIAL_TIMEOUT, conn.open_bi())
        .await
        .context("open_bi timeout")??;

    let header = serde_json::to_vec(&entry.header)?;
    anyhow::ensure!(header.len() <= MAX_CUSTODY_HEADER, "header too large");
    send_all(&mut send, &(header.len() as u32).to_le_bytes()).await?;
    send_all(&mut send, &header).await?;

    // The custodian decides before bytes flow (quota/trust/signature) so 64MB is not sent only to be rejected.
    let mut verdict = [0u8; 1];
    recv_exact(&mut recv, &mut verdict).await?;
    if verdict[0] != OFFER_SEND {
        return Ok(false);
    }

    let bin_path = node.custody.bin_path(custody_id).context("invalid custody_id")?;
    let mut file = tokio::fs::File::open(&bin_path).await.context("buka .bin")?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        send_all(&mut send, &buf[..n]).await?;
    }
    send.finish().ok();

    let reply = recv_to_end(&mut recv, 4096).await?;
    Ok(serde_json::from_slice::<serde_json::Value>(&reply)
        .ok()
        .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
        .unwrap_or(false))
}


#[derive(Clone)]
pub(crate) struct CustodyStoreProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for CustodyStoreProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustodyStoreProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for CustodyStoreProto {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        crate::liveness::mark_alive(&self.node, &from).await;
        // Gate before reading anything: only known contacts may deposit with us.
        let known = self.node.contacts.lock().await.is_known(&from);
        if !known {
            warn!(from = %from, "custody: deposit refused, custodian is not a known contact");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = accept_one(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "custody: deposit receive failed");
                break;
            }
        }
        Ok(())
    }
}

async fn accept_one(
    node: &Node,
    from: &str,
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
) -> Result<()> {
    let mut len_buf = [0u8; 4];
    recv_exact(recv, &mut len_buf).await?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(
        header_len > 0 && header_len <= MAX_CUSTODY_HEADER,
        "implausible header_len"
    );
    let mut header_buf = vec![0u8; header_len];
    recv_exact(recv, &mut header_buf).await?;
    let header: CustodyHeader = serde_json::from_slice(&header_buf)?;

    // Connection identity must match the header sender (as in `handle_proxy_store`).
    let now = now_ms();
    let ttl = header.ttl_secs.min(MAX_CUSTODY_TTL_SECS);
    if from != header.sender
        || !is_hex64(&header.blob_id)
        || !is_hex64(&header.recipient)
        || header.recipient == node.self_id
        || header.size > crate::blob::MAX_BLOB as u64
        || header.ct_size > MAX_CUSTODY_CIPHERTEXT
        || !is_hex64(&header.ct_sha256)
        || !is_hex64(&header.sender_enc_pubkey)
        || !custody_time_valid(header.issued_at, header.ttl_secs, now)
        || !verify_custody_signature(&header)
    {
        info!(from = %from, "custody: deposit rejected (invalid/expired header)");
        send_all(send, &[OFFER_HAVE]).await.ok();
        send.finish().ok();
        return Ok(());
    }

    let custody_id = custody_id_of(&header.sender, &header.recipient, &header.blob_id);
    let Some(_guard) = InflightGuard::try_acquire(&node.custody_inflight, &custody_id) else {
        send_all(send, &[OFFER_HAVE]).await.ok();
        send.finish().ok();
        return Ok(());
    };

    // Pre-flight quota; in `spawn_blocking` because each check scans the directory.
    let store = node.custody.clone();
    let (sender, recipient, ct_size) = (
        header.sender.clone(),
        header.recipient.clone(),
        header.ct_size,
    );
    let skip = node.custody_inflight.clone();
    let cap = max_custody_total_bytes();
    // Measure first, evict nothing until the offer is known to be accepted, so a tiny doomed offer cannot wipe others' deposits.
    let store2 = store.clone();
    let (sender2, recipient2) = (sender.clone(), recipient.clone());
    let measured = tokio::task::spawn_blocking(move || {
        if store2.count_for_pair(&sender2, &recipient2) >= MAX_CUSTODY_PER_PAIR {
            return Err("per-pair deposit quota full");
        }
        Ok((store2.total_disk_bytes(), store2.bytes_for_sender(&sender2)))
    })
    .await
    .unwrap_or(Err("quota check failed"));

    let reservation = match measured {
        Ok((committed_total, committed_sender)) => {
            match ReservationGuard::try_reserve(
                &node.custody_reservations,
                &header.sender,
                header.ct_size,
                committed_total,
                committed_sender,
                cap,
            ) {
                Some(r) => Ok(r),
                None => {
                    // Only now evict the oldest, then retry once; a failed check rejects explicitly rather than via a sentinel that overflows in release.
                    match tokio::task::spawn_blocking(move || {
                        store.evict_lru_until_under(cap.saturating_sub(ct_size), &skip);
                        (store.total_disk_bytes(), store.bytes_for_sender(&sender))
                    })
                    .await
                    {
                        Ok((total, per_sender)) => ReservationGuard::try_reserve(
                            &node.custody_reservations,
                            &header.sender,
                            header.ct_size,
                            total,
                            per_sender,
                            cap,
                        )
                        .ok_or("quota/cap full (including in-flight)"),
                        Err(_) => Err("quota check failed"),
                    }
                }
            }
        }
        Err(e) => Err(e),
    };
    // Reservation held until commit; committed totals alone let N concurrent streams pass.
    let _reservation = match reservation {
        Ok(r) => r,
        Err(reason) => {
            info!(from = %from, reason, "custody: deposit rejected");
            send_all(send, &[OFFER_HAVE]).await.ok();
            send.finish().ok();
            return Ok(());
        }
    };

    send_all(send, &[OFFER_SEND]).await?;

    let part_path = node.custody.part_path(&custody_id).context("invalid custody_id")?;
    let bin_path = node.custody.bin_path(&custody_id).context("invalid custody_id")?;
    let mut file = tokio::fs::File::create(&part_path).await?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut buf = vec![0u8; CHUNK];
    let outcome: Result<()> = async {
        loop {
            // Per-read idle timeout so a stalled peer cannot hold this task forever.
            let n = match tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read(&mut buf))
                .await
                .context("read deposit bytes: peer idle past limit")??
            {
                Some(n) if n > 0 => n,
                _ => break,
            };
            received += n as u64;
            anyhow::ensure!(received <= header.ct_size, "bytes exceed header ct_size");
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).await?;
        }
        file.flush().await?;
        anyhow::ensure!(received == header.ct_size, "bytes short of ct_size");
        anyhow::ensure!(
            to_hex(hasher.finalize().as_slice()) == header.ct_sha256,
            "ct_sha256 does not match signed header"
        );
        Ok(())
    }
    .await;
    drop(file);

    if let Err(e) = outcome {
        let _ = tokio::fs::remove_file(&part_path).await;
        warn!(from = %from, error = %e, "custody: deposit bytes rejected");
        let _ = send_all(send, br#"{"ok":false}"#).await;
        send.finish().ok();
        return Ok(());
    }

    tokio::fs::rename(&part_path, &bin_path).await?;
    let entry = CustodyEntry {
        header,
        received_at: now,
        expires_at: now + (ttl as i64) * 1000,
        replicas: 0,
        local: false,
    };
    node.custody.commit(&custody_id, &entry)?;
    info!(from = %from, custody_id = %custody_id, bytes = received, "custody: deposit received");

    send_all(send, br#"{"ok":true}"#).await?;
    send.finish().ok();
    Ok(())
}


#[derive(Clone)]
pub(crate) struct CustodyDeliverProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for CustodyDeliverProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustodyDeliverProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for CustodyDeliverProto {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        // Liveness proof only for contacts; seeding it for strangers pollutes data `retain_known` must prune.
        if self.node.contacts.lock().await.is_known(&from) {
            crate::liveness::mark_alive(&self.node, &from).await;
        }
        // Deliberately no `is_known(from)` gate: the knocker is the custodian; the original sender in the header is checked in `receive_one_custody`.
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = receive_one_custody(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "custody: delivery failed midway");
                break;
            }
        }
        Ok(())
    }
}

async fn receive_one_custody(
    node: &Node,
    from: &str,
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
) -> Result<()> {
    // No contact gate on this path, so every read must have a timeout or `[u32 len]` then silence pins a task and buffer.
    let mut len_buf = [0u8; 4];
    recv_exact(recv, &mut len_buf).await?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(
        header_len > 0 && header_len <= MAX_CUSTODY_HEADER,
        "implausible header_len"
    );
    let mut header_buf = vec![0u8; header_len];
    recv_exact(recv, &mut header_buf).await?;
    let header: CustodyHeader = serde_json::from_slice(&header_buf)?;

    let finish = |send: &mut iroh::endpoint::SendStream| {
        let _ = send.finish();
    };

    // Unfixable garbage: answer HAVE so the custodian drops it; `issued_at` closes replay after the user deletes the file.
    let now = now_ms();
    if header.recipient != node.self_id
        || !is_hex64(&header.blob_id)
        || header.size > crate::blob::MAX_BLOB as u64
        || header.ct_size > MAX_CUSTODY_CIPHERTEXT
        || !is_hex64(&header.ct_sha256)
        || !is_hex64(&header.sender_enc_pubkey)
        || !custody_time_valid(header.issued_at, header.ttl_secs, now)
        || !verify_custody_signature(&header)
    {
        info!(from = %from, "custody: delivery rejected (invalid/expired header)");
        send_all(send, &[OFFER_HAVE]).await.ok();
        finish(send);
        return Ok(());
    }

    // Original sender not yet a contact: BUSY, not HAVE, since that can change. Take the guard into a variable so the lock is not held across `write_all().await`.
    let sender_known = node.contacts.lock().await.is_known(&header.sender);
    if !sender_known {
        send_all(send, &[OFFER_BUSY]).await.ok();
        finish(send);
        return Ok(());
    }

    let final_path = node.incoming_dir.join(&header.blob_id);
    if final_path.exists() {
        send_all(send, &[OFFER_HAVE]).await.ok();
        finish(send);
        return Ok(());
    }

    // Reservation so concurrent custodians do not each stream the same 64MB; also honored by `blob::pull_blob` to avoid a duplicate `file` event (double DChat message).
    let Some(_guard) = InflightGuard::try_acquire(&node.blob_inflight, &header.blob_id) else {
        send_all(send, &[OFFER_BUSY]).await.ok();
        finish(send);
        return Ok(());
    };

    let shared = {
        let mut store = node.contacts.lock().await;
        store
            .enc_pubkey_of(&header.sender)
            .filter(|k| k == &header.sender_enc_pubkey)
            .and_then(|k| crate::crypto::derive_shared_key(&node.enc_secret, &k))
    };
    // Header enc_pubkey must equal the one in our directory, else the bytes use a key not owned by the sender.
    let Some(shared) = shared else {
        send_all(send, &[OFFER_BUSY]).await.ok();
        finish(send);
        return Ok(());
    };
    // Name and mime are only readable here; they are sealed for us.
    let meta = open_meta(&shared, &header);

    send_all(send, &[OFFER_SEND]).await?;

    let tmp_path = node.incoming_dir.join(format!("{}.custody.tmp", crate::util::next_ts()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let outcome: Result<u64> = tokio::time::timeout(CUSTODY_STREAM_TIMEOUT, async {
        // `take` stops at `ct_size` so the custodian cannot append bytes after the valid payload.
        let mut reader = (&mut *recv).take(header.ct_size);
        let (plain_size, plain_sha256) =
            decrypt_stream(&shared, &mut reader, &mut file, MAX_CUSTODY_CIPHERTEXT).await?;
        // Integrity anchor: swapped/dropped/reordered chunks are detected here; never skip this check.
        anyhow::ensure!(plain_sha256 == header.blob_id, "sha256 plaintext ≠ blob_id");
        anyhow::ensure!(plain_size == header.size, "plaintext size != header");
        Ok(plain_size)
    })
    .await
    .unwrap_or_else(|_| Err(anyhow::anyhow!("delivery exceeded total timeout")));
    drop(file);

    let plain_size = match outcome {
        Ok(n) => n,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            warn!(from = %from, error = %e, "custody: delivery rejected after decryption");
            send_all(send, br#"{"ok":false}"#).await.ok();
            finish(send);
            return Ok(());
        }
    };

    tokio::fs::rename(&tmp_path, &final_path).await?;
    // `.mime` is required: `get_blob` reads it, without it media renders broken.
    let mime = if meta.mime.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        meta.mime.clone()
    };
    let _ = tokio::fs::write(
        node.incoming_dir.join(format!("{}.mime", header.blob_id)),
        mime.as_bytes(),
    )
    .await;
    node.blobs
        .stamp(&header.blob_id, crate::blob_store::BlobOrigin::Remote, now_ms());

    // `from` is the original sender, not the custodian (`retryMissingBlobsFrom` uses it); event shape matches `blob::receive_one` so browser/PHP are unaware of custody.
    emit(
        &node.events,
        json!({
            "type": "file", "from": header.sender, "name": meta.name,
            "mime": mime, "size": plain_size, "id": header.blob_id, "via": "custody",
        }),
    );
    info!(
        from = %from, sender = %header.sender, blob_id = %header.blob_id,
        "custody: bytes landed via custodian"
    );

    send_all(send, br#"{"ok":true}"#).await?;
    finish(send);
    Ok(())
}


/// Tick interval; its own task rather than `spawn_maintenance` so a slow 64MB delivery does not delay contact-sync, liveness and sweeps.
const CUSTODY_TICK: Duration = Duration::from_secs(90);
/// Deliveries allowed per tick (wall-clock and bandwidth cap).
const CUSTODY_DELIVER_PER_TICK: usize = 2;
/// Cap for one delivery (dial plus all bytes), as loose as `CUSTODY_STREAM_TIMEOUT` because there is no resume; stalled peers are caught by the per-op idle timeout.
const CUSTODY_DELIVER_TIMEOUT: Duration = Duration::from_secs(960);
/// Local entries retried for re-replication per tick (each up to 3 dials).
const CUSTODY_REPLICATE_PER_TICK: usize = 2;
/// Orphan `.part`/`.tmp` older than this are swept.
const STALE_PART_MS: i64 = 3600 * 1000;

pub(crate) fn spawn_custody_delivery(node: Node) {
    let sweeper = node.clone();
    // Housekeeping is its own task: a delivery tick can take about 2 hours on slow links, and orphan `.part` files count toward quota meanwhile.
    tokio::spawn(async move {
        // Half-tick offset is hygiene only; the real guard is the in-flight check before each deletion (same mutex as `InflightGuard`).
        tokio::time::sleep(CUSTODY_TICK / 2).await;
        loop {
            tokio::time::sleep(CUSTODY_TICK).await;
            custody_sweep(&sweeper).await;
        }
    });
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(CUSTODY_TICK).await;
            custody_tick(&node).await;
        }
    });
}

async fn custody_tick(node: &Node) {
    let store = node.custody.clone();
    let index = match tokio::task::spawn_blocking(move || store.index_by_recipient()).await {
        Ok(i) => i,
        Err(_) => return,
    };

    if !index.is_empty() {
        // Free (in-memory) reachability signals; a fresh dial via the ~200 byte offer handshake is the last resort.
        let mut reachable: HashSet<String> = node.online_peer_ids().await.into_iter().collect();
        reachable.extend(
            node.pinned_links
                .lock()
                .await
                .iter()
                .filter(|(_, l)| l.connected)
                .map(|(id, _)| id.clone()),
        );
        reachable.extend(node.lan_neighbors.lock().await.keys().cloned());

        let now = now_ms();
        let dead: HashSet<String> = {
            let snap = node.liveness.lock().await.snapshot();
            snap.iter()
                .filter(|(_, e)| crate::liveness::is_stale(Some(e), now, node.liveness_policy))
                .map(|(id, _)| id.clone())
                .collect()
        };
        let backoff = node.custody_backoff.lock().await.clone();

        let targets = deliverable_targets(
            &index,
            &reachable,
            &dead,
            &backoff,
            now,
            CUSTODY_DELIVER_PER_TICK,
        );
        for target in targets {
            let Some(entry) = node.custody.get(&target.custody_id) else {
                continue;
            };
            // Guard taken before dialing, not inside `deliver_one` after the offer, or parallel eviction could drop the deposit during the dial+offer window.
            let Some(_guard) = InflightGuard::try_acquire(&node.custody_inflight, &target.custody_id)
            else {
                continue;
            };
            match tokio::time::timeout(
                CUSTODY_DELIVER_TIMEOUT,
                deliver_one(node, &target.custody_id, &entry),
            )
            .await
            {
                Ok(Ok(true)) => {
                    node.custody.remove(&target.custody_id);
                    node.custody_backoff.lock().await.remove(&target.recipient);
                    info!(custody_id = %target.custody_id, "custody: deposit fully delivered");
                }
                Ok(Ok(false)) => bump_backoff(node, &target.recipient).await,
                Ok(Err(e)) => {
                    info!(recipient = %target.recipient, error = %e, "custody: delivery failed");
                    bump_backoff(node, &target.recipient).await;
                }
                Err(_) => {
                    warn!(recipient = %target.recipient, "custody: delivery timed out");
                    bump_backoff(node, &target.recipient).await;
                }
            }
        }
    }

    // Re-replicate local entries with no custodian yet; mailbox gives up after one try and fails when all contacts are offline.
    let store = node.custody.clone();
    let pending_local = tokio::task::spawn_blocking(move || {
        store
            .all()
            .into_iter()
            .filter(|(_, e)| e.local && e.replicas == 0)
            .take(CUSTODY_REPLICATE_PER_TICK)
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    for (custody_id, entry) in pending_local {
        push_to_custodians(node, &custody_id, &entry).await;
    }
}

/// Pure housekeeping, never touches the network; see `spawn_custody_delivery`.
async fn custody_sweep(node: &Node) {
    let now = now_ms();
    let store = node.custody.clone();
    let skip = node.custody_inflight.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let expired = store.sweep_expired(now, &skip);
        let parts = store.sweep_stale_parts(now, STALE_PART_MS);
        store.evict_lru_until_under(max_custody_total_bytes(), &skip);
        if expired > 0 || parts > 0 {
            info!(expired, parts, "custody: periodic sweep");
        }
    })
    .await;
}

async fn bump_backoff(node: &Node, recipient: &str) {
    let mut map = node.custody_backoff.lock().await;
    let attempts = map.get(recipient).map(|(_, a)| a.saturating_add(1)).unwrap_or(0);
    let next = now_ms() + backoff_delay_ms(attempts);
    map.insert(recipient.to_string(), (next, attempts));
    // Grows for the process lifetime otherwise; recipients can be any endpoint chosen by the sender.
    if map.len() > MAX_BACKOFF_ENTRIES {
        let now = now_ms();
        map.retain(|_, (next_at, _)| *next_at > now);
        if map.len() > MAX_BACKOFF_ENTRIES {
            let mut by_time: Vec<(String, i64)> =
                map.iter().map(|(k, (t, _))| (k.clone(), *t)).collect();
            by_time.sort_by_key(|(_, t)| *t);
            for (k, _) in by_time.into_iter().take(map.len() - MAX_BACKOFF_ENTRIES) {
                map.remove(&k);
            }
        }
    }
}

// The `incoming/` `.tmp` sweep lives in `blob_store::sweep_stale_tmp`; one owner per directory.

/// `Ok(true)` = deposit may be removed (landed, or recipient already has it); `Ok(false)` = recipient asked to retry later.
async fn deliver_one(node: &Node, custody_id: &str, entry: &CustodyEntry) -> Result<bool> {
    let peer: EndpointId = entry.header.recipient.parse().context("invalid recipient")?;
    let conn = tokio::time::timeout(
        CUSTODY_DIAL_TIMEOUT,
        node.endpoint.connect(peer, CUSTODY_DELIVER_ALPN),
    )
    .await
    .context("dial timeout")??;
    let (mut send, mut recv) = tokio::time::timeout(CUSTODY_DIAL_TIMEOUT, conn.open_bi())
        .await
        .context("open_bi timeout")??;

    let header = serde_json::to_vec(&entry.header)?;
    anyhow::ensure!(header.len() <= MAX_CUSTODY_HEADER, "header too large");
    send_all(&mut send, &(header.len() as u32).to_le_bytes()).await?;
    send_all(&mut send, &header).await?;

    let mut verdict = [0u8; 1];
    recv_exact(&mut recv, &mut verdict).await?;
    match verdict[0] {
        OFFER_HAVE => return Ok(true), // already has it = success, not failure
        OFFER_BUSY => return Ok(false),
        OFFER_SEND => {}
        other => anyhow::bail!("unknown offer reply: {other}"),
    }

    // Guard already held by the caller (`custody_tick`) since before the dial; taking it here would fail.
    let bin_path = node.custody.bin_path(custody_id).context("invalid custody_id")?;
    let mut file = tokio::fs::File::open(&bin_path).await?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        send_all(&mut send, &buf[..n]).await?;
    }
    send.finish().ok();

    let reply = recv_to_end(&mut recv, 4096).await?;
    let ok = serde_json::from_slice::<serde_json::Value>(&reply)
        .ok()
        .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
        .unwrap_or(false);
    Ok(ok)
}


/// `GET /custody/status` returns `{count, bytes}`; lets e2e tests assert without shelling into the container.
pub(crate) async fn custody_status(State(node): State<Node>) -> impl IntoResponse {
    let store = node.custody.clone();
    // A failed measurement must not read as an empty store, or e2e would pass falsely on `(0, 0)`.
    match tokio::task::spawn_blocking(move || store.status()).await {
        Ok((count, bytes)) => Json(json!({
            "ok": true, "count": count, "bytes": bytes, "cap": max_custody_total_bytes(),
        }))
        .into_response(),
        Err(_) => (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "failed to read custody store" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{derive_shared_key, public_hex};
    use rand_core::OsRng;
    use x25519_dalek::StaticSecret;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "p2pd-custody-test-{tag}-{}",
            crate::util::next_ts()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn inflight_of(ids: &[String]) -> InflightSet {
        std::sync::Arc::new(std::sync::Mutex::new(ids.iter().cloned().collect()))
    }

    fn shared_pair() -> ([u8; 32], [u8; 32]) {
        let a = StaticSecret::random_from_rng(OsRng);
        let b = StaticSecret::random_from_rng(OsRng);
        (
            derive_shared_key(&a, &public_hex(&b)).unwrap(),
            derive_shared_key(&b, &public_hex(&a)).unwrap(),
        )
    }

    fn header_fixture() -> CustodyHeader {
        CustodyHeader {
            blob_id: "a".repeat(64),
            recipient: "b".repeat(64),
            sender: "c".repeat(64),
            sender_enc_pubkey: "d".repeat(64),
            sealed: "0102".repeat(8),
            sealed_nonce: "09".repeat(12),
            size: 10,
            ct_size: 42,
            ct_sha256: "e".repeat(64),
            ttl_secs: 3600,
            issued_at: 1_700_000_000_000,
            signature: String::new(),
        }
    }

    fn entry_fixture(recipient: &str, received_at: i64, expires_at: i64) -> CustodyEntry {
        let mut h = header_fixture();
        h.recipient = recipient.to_string();
        CustodyEntry {
            header: h,
            received_at,
            expires_at,
            replicas: 0,
            local: false,
        }
    }

    /// Puts a full entry (meta + bin) straight into the store, replacing the wire path.
    fn seed(store: &CustodyStore, id: &str, entry: &CustodyEntry, bin_len: usize) {
        std::fs::write(store.bin_path(id).unwrap(), vec![7u8; bin_len]).unwrap();
        store.commit(id, entry).unwrap();
    }

    #[tokio::test]
    async fn chunked_roundtrip_hash_equals_blob_id() {
        let (ka, kb) = shared_pair();
        // More than 2 chunks so framing is really exercised.
        let plain: Vec<u8> = (0..(CHUNK * 2 + 1234)).map(|i| (i % 251) as u8).collect();

        let mut ct = Vec::new();
        let (psize, ctsize, ct_hash, plain_hash) =
            encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();
        assert_eq!(psize, plain.len() as u64);
        assert_eq!(ctsize, ct.len() as u64);
        assert_eq!(ct_hash, to_hex(Sha256::digest(&ct).as_slice()));
        assert_eq!(plain_hash, to_hex(Sha256::digest(&plain).as_slice()));

        let mut out = Vec::new();
        let (osize, ohash) = decrypt_stream(&kb, &mut ct.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT)
            .await
            .unwrap();
        assert_eq!(out, plain, "plaintext must be intact");
        assert_eq!(osize, psize);
        assert_eq!(ohash, plain_hash, "plaintext hash = blob_id, the integrity anchor");
    }

    /// Reordered frames stay AEAD-valid; only the plaintext hash catches it.
    #[tokio::test]
    async fn chunk_reorder_detected() {
        let (ka, kb) = shared_pair();
        let plain: Vec<u8> = (0..(CHUNK * 2)).map(|i| (i % 97) as u8).collect();
        let mut ct = Vec::new();
        let (_, _, _, plain_hash) = encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();

        // Split into frames, then reverse the order.
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut i = 0;
        while i < ct.len() {
            let len = u32::from_le_bytes(ct[i..i + 4].try_into().unwrap()) as usize;
            frames.push(ct[i..i + 4 + len].to_vec());
            i += 4 + len;
        }
        assert!(frames.len() >= 2, "need at least 2 frames to test reorder");
        frames.reverse();
        let swapped: Vec<u8> = frames.concat();

        let mut out = Vec::new();
        let (_, ohash) =
            decrypt_stream(&kb, &mut swapped.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT)
                .await
                .unwrap();
        assert_ne!(ohash, plain_hash, "reorder must change the plaintext hash");
    }

    #[tokio::test]
    async fn chunk_loss_detected() {
        let (ka, kb) = shared_pair();
        let plain: Vec<u8> = (0..(CHUNK * 2)).map(|i| (i % 89) as u8).collect();
        let mut ct = Vec::new();
        let (_, _, _, plain_hash) = encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();

        let first_len = u32::from_le_bytes(ct[0..4].try_into().unwrap()) as usize;
        let truncated = ct[..4 + first_len].to_vec(); // second frame dropped

        let mut out = Vec::new();
        let (_, ohash) =
            decrypt_stream(&kb, &mut truncated.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT)
                .await
                .unwrap();
        assert_ne!(ohash, plain_hash, "a lost chunk must be detected via the hash");
    }

    #[tokio::test]
    async fn tampered_ciphertext_fails_aead() {
        let (ka, kb) = shared_pair();
        let plain = vec![3u8; 1000];
        let mut ct = Vec::new();
        encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();
        let last = ct.len() - 1;
        ct[last] ^= 0xff;

        let mut out = Vec::new();
        let res = decrypt_stream(&kb, &mut ct.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT).await;
        assert!(res.is_err(), "a corrupt AEAD tag must fail, not pass silently");
    }

    #[tokio::test]
    async fn frame_len_above_max_rejected() {
        let (_, kb) = shared_pair();
        // Claim a huge frame without its bytes: if allocation preceded validation this would blow up RAM.
        let mut evil = Vec::new();
        evil.extend_from_slice(&(u32::MAX).to_le_bytes());
        let mut out = Vec::new();
        let res = decrypt_stream(&kb, &mut evil.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT).await;
        assert!(res.is_err(), "frame_len above MAX_CUSTODY_FRAME must be rejected");
    }

    #[tokio::test]
    async fn max_ciphertext_leaves_aead_overhead() {
        // Regression: a file of exactly 64MB must fit; overhead is 32 bytes per 256KB.
        let frames = (crate::blob::MAX_BLOB as u64).div_ceil(CHUNK as u64);
        let overhead = frames * (4 + NONCE_LEN as u64 + 16);
        assert!(
            crate::blob::MAX_BLOB as u64 + overhead <= MAX_CUSTODY_CIPHERTEXT,
            "MAX_CUSTODY_CIPHERTEXT too tight: needs {overhead} bytes of overhead"
        );
    }

    #[test]
    fn signing_bytes_cover_ct_sha256_seal_and_time() {
        let base = header_fixture();
        let mut m = base.clone();
        m.sealed = "aabb".repeat(8);
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&m), "seal must be covered");

        let mut w = base.clone();
        w.issued_at += 1;
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&w), "issued_at must be covered");

        let mut c = base.clone();
        c.ct_sha256 = "f".repeat(64);
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&c), "ct_sha256 must be covered");

        let mut s = base.clone();
        s.size = 11;
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&s), "size must be covered");

        let mut sig = base.clone();
        sig.signature = "deadbeef".into();
        assert_eq!(
            custody_signing_bytes(&base),
            custody_signing_bytes(&sig),
            "the signature itself must not be signed"
        );
    }

    #[test]
    fn custody_id_rejects_traversal() {
        let dir = tmp_dir("traversal");
        let store = CustodyStore::new(dir).unwrap();
        assert!(store.meta_path("../../etc/passwd").is_none());
        assert!(store.bin_path("").is_none());
        assert!(store.part_path("g".repeat(64).as_str()).is_none(), "non-hex rejected");

        let id = custody_id_of("s", "r", "b");
        assert!(is_hex64(&id));
        assert_eq!(id, custody_id_of("s", "r", "b"), "deterministic, same on all 3 custodians");
        assert_ne!(id, custody_id_of("s", "r2", "b"));
    }

    #[test]
    fn store_roundtrip_and_sweep() {
        let store = CustodyStore::new(tmp_dir("sweep")).unwrap();
        let id_a = custody_id_of("s1", "r1", "b1");
        let id_b = custody_id_of("s1", "r2", "b2");
        seed(&store, &id_a, &entry_fixture("r1", 100, 1_000), 128);
        seed(&store, &id_b, &entry_fixture("r2", 200, 9_000), 128);

        assert_eq!(store.all().len(), 2);
        assert!(store.get(&id_a).is_some());
        assert_eq!(store.index_by_recipient().len(), 2);

        let n = store.sweep_expired(5_000, &inflight_of(&[]));
        assert_eq!(n, 1, "only expired entries are swept");
        assert!(store.get(&id_a).is_none());
        assert!(!store.bin_path(&id_a).unwrap().exists(), ".bin is deleted too");
        assert!(store.get(&id_b).is_some());

        assert_eq!(
            store.sweep_expired(99_000, &inflight_of(std::slice::from_ref(&id_b))),
            0,
            "in-flight must not be swept"
        );
    }

    #[test]
    fn meta_without_bin_ignored() {
        let store = CustodyStore::new(tmp_dir("orphan")).unwrap();
        let id = custody_id_of("s", "r", "b");
        store.commit(&id, &entry_fixture("r", 1, 9_999)).unwrap(); // no .bin
        assert!(store.all().is_empty(), "meta without bytes is a failed leftover, must be ignored");
    }

    #[test]
    fn evict_skips_part_and_inflight() {
        let store = CustodyStore::new(tmp_dir("evict")).unwrap();
        let old = custody_id_of("s", "r1", "b1");
        let mid = custody_id_of("s", "r2", "b2");
        let busy = custody_id_of("s", "r3", "b3");
        let mut e_old = entry_fixture("r1", 10, 99_999);
        e_old.header.ct_size = 4096;
        let mut e_mid = entry_fixture("r2", 20, 99_999);
        e_mid.header.ct_size = 4096;
        let mut e_busy = entry_fixture("r3", 5, 99_999);
        e_busy.header.ct_size = 4096;
        seed(&store, &old, &e_old, 4096);
        seed(&store, &mid, &e_mid, 4096);
        seed(&store, &busy, &e_busy, 4096);

        // An in-progress `.part` counts as disk load.
        std::fs::write(store.part_path(&custody_id_of("s", "r4", "b4")).unwrap(), vec![0u8; 4096])
            .unwrap();
        assert!(store.total_disk_bytes() >= 16_384);

        store.evict_lru_until_under(9_000, &inflight_of(std::slice::from_ref(&busy)));
        assert!(store.get(&busy).is_some(), "in-flight must not be evicted");
        assert!(store.get(&old).is_none(), "oldest is evicted first");
    }

    #[test]
    fn per_sender_and_pair_quota_counted() {
        let store = CustodyStore::new(tmp_dir("kuota")).unwrap();
        for i in 0..3 {
            let id = custody_id_of("s1", "r1", &format!("b{i}"));
            let mut e = entry_fixture("r1", i as i64, 99_999);
            e.header.sender = "s1".into();
            e.header.ct_size = 1_000;
            seed(&store, &id, &e, 32);
        }
        let mut lokal = entry_fixture("r1", 9, 99_999);
        lokal.header.sender = "s1".into();
        lokal.header.ct_size = 500_000;
        lokal.local = true;
        seed(&store, &custody_id_of("s1", "r1", "lokal"), &lokal, 32);

        assert_eq!(store.count_for_pair("s1", "r1"), 3, "local entries do not count toward guest quota");
        assert_eq!(store.bytes_for_sender("s1"), 3_000);
        assert_eq!(store.count_for_pair("s1", "rX"), 0);
    }

    #[test]
    fn sweep_part_only_old() {
        let store = CustodyStore::new(tmp_dir("part")).unwrap();
        let id = custody_id_of("s", "r", "b");
        std::fs::write(store.part_path(&id).unwrap(), b"x").unwrap();
        assert_eq!(store.sweep_stale_parts(crate::util::now_ms(), 3_600_000), 0, "fresh ones are left alone");
        assert_eq!(store.sweep_stale_parts(crate::util::now_ms() + 7_200_000, 3_600_000), 1);
    }

    #[test]
    fn pick_custodians_drops_self_and_recipient_cap_3() {
        let contacts: Vec<String> = ["me", "rcpt", "a", "b", "c", "d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let picked = pick_custodians(&contacts, "me", "rcpt", MAX_CUSTODIANS);
        assert_eq!(picked, vec!["a", "b", "c"]);
        assert!(pick_custodians(&["me".into()], "me", "rcpt", 3).is_empty());
    }

    #[test]
    fn sealed_metadata_unreadable_by_custodian() {
        let (ka, kb) = shared_pair();
        let (sealed, nonce) = seal_meta(&ka, "hasil-usg-anak-pertama.jpg", "image/jpeg").unwrap();

        // The custodian holds the header as-is; the file name must not appear in it.
        let mut h = header_fixture();
        h.sealed = sealed;
        h.sealed_nonce = nonce;
        let wire = serde_json::to_vec(&h).unwrap();
        let wire_str = String::from_utf8_lossy(&wire);
        assert!(!wire_str.contains("usg"), "file name leaked to the custodian wire");
        assert!(!wire_str.contains("image/jpeg"), "mime leaked to the custodian wire");

        // The recipient opens it.
        let meta = open_meta(&kb, &h);
        assert_eq!(meta.name, "hasil-usg-anak-pertama.jpg");
        assert_eq!(meta.mime, "image/jpeg");

        // Another key cannot open it, and corrupt metadata must not fail the file.
        let (kc, _) = shared_pair();
        assert_eq!(open_meta(&kc, &h).name, "", "a foreign key must fail and fall back to default");
    }

    #[test]
    fn seal_truncates_overlong_name_and_mime() {
        let (ka, kb) = shared_pair();
        let (sealed, nonce) = seal_meta(&ka, &"n".repeat(5000), &"m".repeat(5000)).unwrap();
        let mut h = header_fixture();
        h.sealed = sealed;
        h.sealed_nonce = nonce;
        let meta = open_meta(&kb, &h);
        assert_eq!(meta.name.chars().count(), MAX_NAME_LEN);
        assert_eq!(meta.mime.chars().count(), MAX_MIME_LEN);
    }

    /// With a 0 separator between two binary fields the custodian could re-split `(sealed, sealed_nonce)` into identical signed bytes; length prefixes prevent it.
    #[test]
    fn signing_bytes_cannot_be_resplit() {
        let mut a = header_fixture();
        a.sealed = "aabb".into();
        a.sealed_nonce = "ccdd".into();
        let mut b = header_fixture();
        b.sealed = "aabbcc".into(); // one "byte" shifted from nonce to sealed
        b.sealed_nonce = "dd".into();
        assert_ne!(
            custody_signing_bytes(&a),
            custody_signing_bytes(&b),
            "re-splitting the seal must change the signed bytes"
        );
    }

    #[test]
    fn future_issued_at_rejected() {
        // Calls the production function used by both gates rather than copying its predicate.
        let now = 1_800_000_000_000i64;
        let ttl = MAX_CUSTODY_TTL_SECS;
        let ttl_ms = (ttl as i64) * 1000;
        assert!(custody_time_valid(now - 1000, ttl, now), "just created is valid");
        assert!(
            custody_time_valid(now + CLOCK_SKEW_MS - 1, ttl, now),
            "reasonable clock skew is tolerated"
        );
        assert!(
            !custody_time_valid(now + CLOCK_SKEW_MS + 1, ttl, now),
            "far future must be rejected; the sender signs its own header"
        );
        assert!(!custody_time_valid(now - ttl_ms - 1, ttl, now), "older than TTL rejected");
        assert!(!custody_time_valid(0, ttl, now), "empty issued_at rejected");
        // A claimed TTL above the cap is clamped to the cap.
        assert!(
            !custody_time_valid(now - ttl_ms - 1, u64::MAX, now),
            "a huge ttl_secs must not extend deposit lifetime"
        );
    }

    #[test]
    fn backoff_applies_to_reachable_recipients() {
        // Regression: backoff checked only for unreachable recipients lets an online refuser monopolize tick slots.
        let mut index: BTreeMap<String, Vec<(String, CustodyEntry)>> = BTreeMap::new();
        for r in ["aaa", "bbb", "ccc"] {
            index.insert(
                r.to_string(),
                vec![(custody_id_of("s", r, "b"), entry_fixture(r, 1, 99_999_999))],
            );
        }
        let reachable: HashSet<String> =
            ["aaa", "bbb", "ccc"].iter().map(|s| s.to_string()).collect();
        let now = 1_000_000i64;
        // "aaa" and "bbb" just failed, so both are cooling down.
        let backoff: HashMap<String, (i64, u32)> = [
            ("aaa".to_string(), (now + REACHABLE_BACKOFF_CAP_MS, 0u32)),
            ("bbb".to_string(), (now + REACHABLE_BACKOFF_CAP_MS, 0u32)),
        ]
        .into_iter()
        .collect();

        let got = deliverable_targets(&index, &reachable, &HashSet::new(), &backoff, now, 2);
        let names: Vec<&str> = got.iter().map(|c| c.recipient.as_str()).collect();
        assert_eq!(names, vec!["ccc"], "entries in backoff must not take tick slots");
    }

    #[test]
    fn reservation_closes_quota_against_parallel_connections() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        let cap = 100u64;
        // Two concurrent streams of 60 bytes: the second must be rejected even with 0 committed.
        let g1 = ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap);
        assert!(g1.is_some());
        assert!(
            ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap).is_none(),
            "second reservation must be rejected"
        );
        drop(g1);
        assert!(
            ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap).is_some(),
            "after the guard is dropped, its share returns"
        );
    }

    /// A huge "assume full" number once passed everything: `overflow-checks` is off in release so `u64::MAX + bytes` wraps; `saturating_add` guards it.
    #[test]
    fn reservation_not_bypassed_by_arithmetic_overflow() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        assert!(
            ReservationGuard::try_reserve(&res, "s", 65 * 1024 * 1024, u64::MAX, 0, 2 << 30)
                .is_none(),
            "a huge committed_total must reject, not wrap and pass"
        );
        assert!(
            ReservationGuard::try_reserve(&res, "s", 65 * 1024 * 1024, 0, u64::MAX, 2 << 30)
                .is_none(),
            "a huge per-sender committed must reject"
        );
    }

    /// Offline recipients are the reason this feature exists; they must get tick slots even when online ones would eat them all.
    #[test]
    fn offline_recipient_always_gets_slot() {
        let mut index: BTreeMap<String, Vec<(String, CustodyEntry)>> = BTreeMap::new();
        for r in ["on1", "on2", "on3", "offline"] {
            index.insert(
                r.to_string(),
                vec![(custody_id_of("s", r, "b"), entry_fixture(r, 1, 99_999_999))],
            );
        }
        let reachable: HashSet<String> =
            ["on1", "on2", "on3"].iter().map(|s| s.to_string()).collect();

        let got = deliverable_targets(
            &index,
            &reachable,
            &HashSet::new(),
            &HashMap::new(),
            1_000_000,
            CUSTODY_DELIVER_PER_TICK,
        );
        assert_eq!(got.len(), CUSTODY_DELIVER_PER_TICK);
        assert!(
            got.iter().any(|c| c.recipient == "offline"),
            "offline must get a reserved slot, not queue behind online"
        );
    }

    #[test]
    fn reservation_honors_per_sender_quota() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        let big = MAX_CUSTODY_PER_SENDER_BYTES;
        assert!(
            ReservationGuard::try_reserve(&res, "s", 1, 0, big, u64::MAX).is_none(),
            "a sender at its limit must not get more"
        );
        assert!(
            ReservationGuard::try_reserve(&res, "lain", 1, 0, 0, u64::MAX).is_some(),
            "other senders are unaffected"
        );
    }

    #[test]
    fn rotation_prevents_one_deposit_blocking_rest() {
        let mut index: BTreeMap<String, Vec<(String, CustodyEntry)>> = BTreeMap::new();
        let entries: Vec<(String, CustodyEntry)> = (0..3)
            .map(|i| {
                (
                    custody_id_of("s", "r", &format!("b{i}")),
                    entry_fixture("r", i as i64, 99_999_999),
                )
            })
            .collect();
        index.insert("r".to_string(), entries.clone());
        let reachable: HashSet<String> = ["r".to_string()].into_iter().collect();

        // Consecutive ticks must touch different deposits, not always entries[0], or one BUSY deposit blocks the rest.
        let picked: HashSet<String> = (0..3)
            .map(|k| {
                deliverable_targets(
                    &index,
                    &reachable,
                    &HashSet::new(),
                    &HashMap::new(),
                    1_000_000 + k * 90_000,
                    10,
                )[0]
                    .custody_id
                    .clone()
            })
            .collect();
        assert_eq!(picked.len(), 3, "three consecutive ticks must touch three different deposits");
    }

    #[test]
    fn backoff_rises_then_caps() {
        assert_eq!(backoff_delay_ms(0), 60_000);
        assert_eq!(backoff_delay_ms(1), 120_000);
        assert_eq!(backoff_delay_ms(30), 6 * 3600 * 1000, "capped at 6 hours, does not explode");
    }

    #[test]
    fn deliverable_targets_honor_backoff_and_dead() {
        let mut index: BTreeMap<String, Vec<(String, CustodyEntry)>> = BTreeMap::new();
        for r in ["online", "dead", "cooling", "unknown"] {
            index.insert(
                r.to_string(),
                vec![(custody_id_of("s", r, "b"), entry_fixture(r, 1, 99_999))],
            );
        }
        let reachable: HashSet<String> = ["online".to_string()].into_iter().collect();
        let dead: HashSet<String> = ["dead".to_string()].into_iter().collect();
        let backoff: HashMap<String, (i64, u32)> =
            [("cooling".to_string(), (5_000i64, 2u32))].into_iter().collect();

        let got = deliverable_targets(&index, &reachable, &dead, &backoff, 1_000, 10);
        let names: Vec<&str> = got.iter().map(|c| c.recipient.as_str()).collect();
        assert_eq!(names, vec!["online", "unknown"], "dead and cooling skipped; absent = still tried");

        // After the backoff window, `cooling` may be tried again.
        let got2 = deliverable_targets(&index, &reachable, &dead, &backoff, 6_000, 10);
        assert_eq!(got2.len(), 3);
        assert_eq!(got2[0].recipient, "online", "reachable goes first");

        // The cap is respected.
        assert_eq!(deliverable_targets(&index, &reachable, &dead, &backoff, 6_000, 1).len(), 1);
    }
}
