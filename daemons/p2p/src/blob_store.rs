//! Bookkeeping and housekeeping of the incoming blob directory (`{runtime_dir}/incoming`).
//! The kernel cannot mark-and-sweep CRDT docs (encrypted, `topic_keys` not persisted), so immunity comes from local origin, app pins (`blob_pins.json`) and a grace period.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::blob::is_valid_blob_id;
use crate::custody::InflightSet;

/// Disk cap of the incoming blob directory; 4x the custody cap since this holds our own data. Env override only, since `config.json` is rewritten on every boot.
pub(crate) const DEFAULT_MAX_INCOMING_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Cap for LOCAL-origin blobs (25% of total, same ratio as `MAX_LOCAL_CUSTODY_BYTES`); without it LRU-immune blobs make the sweeper churn.
pub(crate) const MAX_LOCAL_INCOMING_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Default TTL; looser than mailbox/custody because bytes here are owned, not in transit. `0` disables TTL.
pub(crate) const DEFAULT_BLOB_TTL_SECS: u64 = 180 * 24 * 3600;
/// Window between a byte landing and a doc/DB referencing it; overridable only for e2e tests.
/// `send_blob` writes blob, `.mime` and `stamp()` without `blob_inflight`, so a non-zero grace closes that gap.
pub(crate) const DEFAULT_BLOB_GRACE_MS: i64 = 24 * 3600 * 1000;
/// Safe window for LEGACY blobs (on disk before this feature, no `.meta`), giving `p2p:blob-pins:sync` time to pin them.
pub(crate) const DEFAULT_BLOB_ADOPT_GRACE_MS: i64 = 14 * 24 * 3600 * 1000;
/// Cap on in-memory access map entries; it would otherwise grow for the process lifetime.
pub(crate) const MAX_ATIME_ENTRIES: usize = 4096;

pub(crate) fn max_incoming_total_bytes() -> u64 {
    env_u64("P2P_BLOB_MAX_BYTES")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_INCOMING_TOTAL_BYTES)
}

/// `0` is VALID here (TTL off), so it must not be filtered with `> 0` like the byte caps.
pub(crate) fn blob_ttl_secs() -> u64 {
    env_u64("P2P_BLOB_TTL_SECS").unwrap_or(DEFAULT_BLOB_TTL_SECS)
}

/// `0` is VALID (no grace); the harness uses it to isolate the quota+LRU path.
pub(crate) fn blob_grace_ms() -> i64 {
    env_u64("P2P_BLOB_GRACE_MS").map_or(DEFAULT_BLOB_GRACE_MS, |v| v as i64)
}

pub(crate) fn blob_adopt_grace_ms() -> i64 {
    env_u64("P2P_BLOB_ADOPT_GRACE_MS").map_or(DEFAULT_BLOB_ADOPT_GRACE_MS, |v| v as i64)
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse::<u64>().ok()
}


/// Byte origin. Only ratchets UP to `Local`, never down.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BlobOrigin {
    /// We uploaded it (`POST /blobs`): we are the pull source for receivers.
    Local,
    /// Landed from a peer (BLOB_ALPN / pull / custody).
    Remote,
    /// Legacy: on disk before bookkeeping existed; treated as `Remote` but protected by `adopt_grace` from the stamp.
    #[default]
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct BlobMeta {
    #[serde(default)]
    pub(crate) origin: BlobOrigin,
    #[serde(default)]
    pub(crate) received_at: i64,
    #[serde(default)]
    pub(crate) last_access: i64,
    #[serde(default)]
    pub(crate) size: u64,
    /// Set only when a legacy blob is adopted: its age is just a guess from mtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) adopted_at: Option<i64>,
}

impl BlobMeta {
    fn fresh(origin: BlobOrigin, now: i64, size: u64) -> Self {
        Self {
            origin,
            received_at: now,
            last_access: now,
            size,
            adopted_at: None,
        }
    }

    /// LRU key: last touch, floored at landing time.
    pub(crate) fn lru_key(&self) -> i64 {
        self.last_access.max(self.received_at)
    }
}

/// mtime in ms with `now` as fallback; `unwrap_or(0)` would make an unreadable mtime mean age 56 years and let TTL delete the blob at once.
fn mtime_ms(meta: &std::fs::Metadata, now: i64) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .filter(|ms| *ms > 0)
        .unwrap_or(now)
}


pub(crate) struct BlobStore {
    dir: PathBuf,
}

impl BlobStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("create blob dir {dir:?}"))?;
        Ok(Self { dir })
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn blob_path(&self, id: &str) -> Option<PathBuf> {
        is_valid_blob_id(id).then(|| self.dir.join(id))
    }
    pub(crate) fn mime_path(&self, id: &str) -> Option<PathBuf> {
        is_valid_blob_id(id).then(|| self.dir.join(format!("{id}.mime")))
    }
    pub(crate) fn meta_path(&self, id: &str) -> Option<PathBuf> {
        is_valid_blob_id(id).then(|| self.dir.join(format!("{id}.meta")))
    }

    /// Explicit tmp name, not `util::atomic_write`: that helper would write `{id}.meta` as `{id}.tmp` and clobber a transfer tmp. The tmp extension stays so leftovers are swept by `sweep_stale_tmp`.
    fn write_meta(&self, id: &str, meta: &BlobMeta) -> Result<()> {
        let path = self.meta_path(id).context("invalid blob id")?;
        let tmp = self.dir.join(format!("{id}.meta.tmp"));
        std::fs::write(&tmp, serde_json::to_vec(meta)?).context("write blob meta")?;
        std::fs::rename(&tmp, &path).context("rename blob meta")?;
        Ok(())
    }

    pub(crate) fn get(&self, id: &str) -> Option<BlobMeta> {
        let path = self.meta_path(id)?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// Stamp after the bytes reach their FINAL place (meta written after rename) so half-made entries are never visible.
    /// Idempotent: re-calling only refreshes the touch and ratchets `origin` up to `Local` when due.
    pub(crate) fn stamp(&self, id: &str, origin: BlobOrigin, now: i64) {
        let Some(blob) = self.blob_path(id) else { return };
        let size = std::fs::metadata(&blob).map(|m| m.len()).unwrap_or(0);
        let meta = match self.get(id) {
            Some(mut prev) => {
                if origin == BlobOrigin::Local {
                    prev.origin = BlobOrigin::Local; // ratchet: up only, never down
                }
                prev.last_access = now;
                prev.size = size;
                prev
            }
            None => BlobMeta::fresh(origin, now, size),
        };
        if let Err(e) = self.write_meta(id, &meta) {
            tracing::warn!(id, error = %e, "failed to write blob meta");
        }
    }

    /// Fold in-memory touches into the sidecar. Called from the tick (in `spawn_blocking`), not the render path, to avoid one disk write per image render.
    pub(crate) fn fold_access(&self, touched: &HashMap<String, i64>) -> usize {
        let mut n = 0;
        for (id, at) in touched {
            let Some(mut meta) = self.get(id) else { continue };
            if meta.last_access >= *at {
                continue;
            }
            meta.last_access = *at;
            if self.write_meta(id, &meta).is_ok() {
                n += 1;
            }
        }
        n
    }

    pub(crate) fn remove(&self, id: &str) {
        for p in [self.blob_path(id), self.mime_path(id), self.meta_path(id)]
            .into_iter()
            .flatten()
        {
            let _ = std::fs::remove_file(p);
        }
    }

    /// ONE `read_dir` for the whole directory. Legacy blobs without `.meta` are synthesized from mtime; read-only, `adopt_legacy` persists them so `GET /blobs/status` never writes.
    pub(crate) fn all(&self, now: i64) -> Vec<(String, BlobMeta)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            // A final blob is exactly the sha256 hex name with no extension, which also filters `.mime`, `.meta` and every `.tmp`.
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_valid_blob_id(name) {
                continue;
            }
            let Ok(fs_meta) = e.metadata() else { continue };
            if !fs_meta.is_file() {
                continue;
            }
            let meta = self.get(name).unwrap_or_else(|| {
                let born = mtime_ms(&fs_meta, now);
                BlobMeta {
                    origin: BlobOrigin::Unknown,
                    received_at: born,
                    last_access: born,
                    size: fs_meta.len(),
                    adopted_at: None, // not adopted yet; `adopt_legacy` stamps it
                }
            });
            out.push((name.to_string(), meta));
        }
        out
    }

    /// Persist the sidecar for legacy blobs; `adopted_at = now` marks the age as a guess so the sweeper holds them for `adopt_grace`.
    pub(crate) fn adopt_legacy(&self, now: i64) -> usize {
        let mut n = 0;
        for (id, mut meta) in self.all(now) {
            if self.meta_path(&id).is_some_and(|p| p.is_file()) {
                continue;
            }
            meta.adopted_at = Some(now);
            if self.write_meta(&id, &meta).is_ok() {
                n += 1;
            }
        }
        n
    }

    /// Includes sidecars and in-flight `.tmp` so the quota stays honest under concurrent transfers.
    pub(crate) fn total_disk_bytes(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .fold(0u64, |acc, m| acc.saturating_add(m.len()))
    }

    /// `(count, bytes, local_bytes)` from a single scan.
    pub(crate) fn status(&self, now: i64) -> (usize, u64, u64) {
        let items = self.all(now);
        let local = items
            .iter()
            .filter(|(_, m)| m.origin == BlobOrigin::Local)
            .fold(0u64, |acc, (_, m)| acc.saturating_add(m.size));
        (items.len(), self.total_disk_bytes(), local)
    }
}


/// `blob_id -> last access ms`; on the hot path (`GET /blobs/{id}`), hence a `std::sync::Mutex`.
pub(crate) type AtimeMap = std::sync::Arc<std::sync::Mutex<HashMap<String, i64>>>;

fn lock_atime(map: &AtimeMap) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
    // A poisoned mutex must not silently stop bookkeeping.
    map.lock().unwrap_or_else(|e| e.into_inner())
}

/// Record one access with zero I/O; the sweeper tick folds it to disk.
pub(crate) fn note_access(map: &AtimeMap, id: &str, now: i64) {
    let mut guard = lock_atime(map);
    if guard.len() >= MAX_ATIME_ENTRIES && !guard.contains_key(id) {
        // Drop the oldest touch rather than reject the new one: the newest is the freshest liveness proof.
        if let Some(oldest) = guard
            .iter()
            .min_by_key(|(_, at)| **at)
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
    }
    guard.insert(id.to_string(), now);
}

pub(crate) fn drain_access(map: &AtimeMap) -> HashMap<String, i64> {
    std::mem::take(&mut *lock_atime(map))
}


/// "May it be swept?" as a PURE function so the four immunities are testable without disk, network or real time.
/// `pinned`/`inflight` are checked by the caller against the LIVE sets right before each deletion.
pub(crate) fn is_evictable(
    meta: &BlobMeta,
    now: i64,
    grace_ms: i64,
    adopt_grace_ms: i64,
    pinned: bool,
    inflight: bool,
) -> bool {
    if pinned || inflight {
        return false;
    }
    if meta.origin == BlobOrigin::Local {
        return false; // we are the only pull source; it has its own cap
    }
    if let Some(adopted) = meta.adopted_at {
        if now < adopted.saturating_add(adopt_grace_ms) {
            return false; // legacy: age is only an mtime guess, do not rush
        }
    }
    now >= meta.lru_key().saturating_add(grace_ms)
}

/// Past TTL? `ttl_secs == 0` disables TTL entirely.
pub(crate) fn is_expired(meta: &BlobMeta, now: i64, ttl_secs: u64) -> bool {
    if ttl_secs == 0 {
        return false;
    }
    let ttl_ms = (ttl_secs as i64).saturating_mul(1000);
    now >= meta.lru_key().saturating_add(ttl_ms)
}

/// Sweep orphaned `*.tmp` (task died mid-transfer) older than `max_age_ms`.
pub(crate) fn sweep_stale_tmp(dir: &Path, now: i64, max_age_ms: i64) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("tmp") {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        // `unwrap_or(0)` is SAFE here: an unreadable mtime means the tmp is swept, and removing an orphan tmp never loses data.
        if crate::custody::file_age_ms(&meta, now) > max_age_ms {
            let _ = std::fs::remove_file(&path);
            n += 1;
        }
    }
    n
}

/// Sidecars without their blob; `send_blob` writes `.mime` without checking the blob write succeeded.
pub(crate) fn sweep_orphan_sidecars(dir: &Path) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        let ext = path.extension().and_then(|x| x.to_str());
        if !matches!(ext, Some("mime") | Some("meta")) {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_valid_blob_id(id) || dir.join(id).is_file() {
            continue;
        }
        let _ = std::fs::remove_file(&path);
        n += 1;
    }
    n
}

/// Remove what passed TTL; returns the number actually deleted.
pub(crate) fn sweep_expired(
    store: &BlobStore,
    pins: &BlobPinSet,
    inflight: &InflightSet,
    now: i64,
    ttl_secs: u64,
    grace_ms: i64,
    adopt_grace_ms: i64,
) -> usize {
    let mut n = 0;
    for (id, meta) in store.all(now) {
        if !is_expired(&meta, now, ttl_secs) {
            continue;
        }
        if !is_evictable(
            &meta,
            now,
            grace_ms,
            adopt_grace_ms,
            is_pinned(pins, &id),
            is_inflight(inflight, &id),
        ) {
            continue;
        }
        store.remove(&id);
        n += 1;
    }
    n
}

/// LRU oldest-first until the total is under `cap`; immune blobs (local/pinned/in-flight/grace) are skipped.
pub(crate) fn evict_lru_until_under(
    store: &BlobStore,
    pins: &BlobPinSet,
    inflight: &InflightSet,
    now: i64,
    cap: u64,
    grace_ms: i64,
    adopt_grace_ms: i64,
) -> usize {
    let mut total = store.total_disk_bytes();
    if total <= cap {
        return 0;
    }
    let mut items = store.all(now);
    items.sort_by_key(|(_, m)| m.lru_key());
    let mut n = 0;
    for (id, meta) in items {
        if total <= cap {
            break;
        }
        if !is_evictable(
            &meta,
            now,
            grace_ms,
            adopt_grace_ms,
            is_pinned(pins, &id),
            is_inflight(inflight, &id),
        ) {
            continue;
        }
        store.remove(&id);
        total = total.saturating_sub(meta.size);
        n += 1;
    }
    n
}

/// SEPARATE cap for local-origin blobs; without it local immunity turns into a leak.
pub(crate) fn evict_local_until_under(
    store: &BlobStore,
    pins: &BlobPinSet,
    inflight: &InflightSet,
    now: i64,
    local_cap: u64,
    grace_ms: i64,
) -> usize {
    let mut items: Vec<(String, BlobMeta)> = store
        .all(now)
        .into_iter()
        .filter(|(_, m)| m.origin == BlobOrigin::Local)
        .collect();
    let mut total = items
        .iter()
        .fold(0u64, |acc, (_, m)| acc.saturating_add(m.size));
    if total <= local_cap {
        return 0;
    }
    items.sort_by_key(|(_, m)| m.lru_key());
    let mut n = 0;
    for (id, meta) in items {
        if total <= local_cap {
            break;
        }
        if is_pinned(pins, &id) || is_inflight(inflight, &id) {
            continue;
        }
        if now < meta.lru_key().saturating_add(grace_ms) {
            continue;
        }
        store.remove(&id);
        total = total.saturating_sub(meta.size);
        n += 1;
    }
    n
}


/// Blobs the app layer declared "do not sweep". Its own file, not a `.meta` field: pins may precede the bytes and must survive a corrupt `.meta`.
/// Not in `pins.rs`, which pins contacts (auto-connect).
#[derive(Serialize, Deserialize, Default)]
struct BlobPinFile {
    #[serde(default)]
    pinned: std::collections::BTreeSet<String>,
}

pub(crate) struct BlobPinStore {
    path: PathBuf,
    pinned: std::collections::BTreeSet<String>,
}

/// `std::sync::Mutex`, not tokio's like `node.pins`, because the sweeper runs in `spawn_blocking`.
pub(crate) type BlobPinSet = std::sync::Arc<std::sync::Mutex<BlobPinStore>>;

impl BlobPinStore {
    pub(crate) fn load_or_create(path: PathBuf) -> Self {
        let pinned = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<BlobPinFile>(&b).ok())
            .map(|f| f.pinned)
            .unwrap_or_default();
        Self { path, pinned }
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        self.pinned.contains(id)
    }

    pub(crate) fn list(&self) -> Vec<String> {
        self.pinned.iter().cloned().collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.pinned.len()
    }

    /// `true` if the set actually changed.
    pub(crate) fn set(&mut self, id: &str, pinned: bool) -> bool {
        if !is_valid_blob_id(id) {
            return false;
        }
        let changed = if pinned {
            self.pinned.insert(id.to_string())
        } else {
            self.pinned.remove(id)
        };
        if changed {
            self.save();
        }
        changed
    }

    fn save(&self) {
        let file = BlobPinFile {
            pinned: self.pinned.clone(),
        };
        match serde_json::to_vec_pretty(&file) {
            Ok(bytes) => {
                if let Err(e) = crate::util::atomic_write(&self.path, &bytes) {
                    tracing::warn!(error = %e, "failed to save blob_pins.json");
                }
            }
            Err(e) => tracing::warn!(error = %e, "failed to serialize blob_pins.json"),
        }
    }
}

pub(crate) fn lock_pins(pins: &BlobPinSet) -> std::sync::MutexGuard<'_, BlobPinStore> {
    pins.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_pinned(pins: &BlobPinSet, id: &str) -> bool {
    lock_pins(pins).contains(id)
}

fn is_inflight(inflight: &InflightSet, id: &str) -> bool {
    inflight
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(id)
}


/// 300s, not 90 like `CUSTODY_TICK`: this disk GC is not time-sensitive, and the offset keeps the two `spawn_blocking` scans out of phase.
const DEFAULT_BLOB_TICK_SECS: u64 = 300;

/// Shortenable via `P2P_BLOB_TICK_SECS` only for e2e tests.
pub(crate) fn blob_tick_secs() -> u64 {
    env_u64("P2P_BLOB_TICK_SECS")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_BLOB_TICK_SECS)
}

fn blob_tick() -> std::time::Duration {
    std::time::Duration::from_secs(blob_tick_secs())
}
/// Orphan `*.tmp` older than this are swept; same value as custody `STALE_PART_MS`.
const STALE_TMP_MS: i64 = 3600 * 1000;

pub(crate) fn spawn_blob_housekeeping(node: crate::state::Node) {
    let tick = blob_tick();
    tokio::spawn(async move {
        loop {
            // Sleep first, work later: at boot nothing needs sweeping and `p2p:blob-pins:sync` may not have set pins yet.
            tokio::time::sleep(tick).await;
            blob_housekeeping(&node).await;
        }
    });
}

async fn blob_housekeeping(node: &crate::state::Node) {
    let now = crate::util::now_ms();
    let store = node.blobs.clone();
    let pins = node.blob_pins.clone();
    let inflight = node.blob_inflight.clone();
    let touched = drain_access(&node.blob_atime);

    let _ = tokio::task::spawn_blocking(move || {
        let folded = store.fold_access(&touched);
        // Adopt first: without `.meta` a legacy blob has no `adopted_at` and the sweep would judge it by raw mtime.
        let adopted = store.adopt_legacy(now);
        let tmps = sweep_stale_tmp(store.dir(), now, STALE_TMP_MS);
        let orphans = sweep_orphan_sidecars(store.dir());

        let ttl = blob_ttl_secs();
        let grace = blob_grace_ms();
        let adopt_grace = blob_adopt_grace_ms();
        let expired = sweep_expired(&store, &pins, &inflight, now, ttl, grace, adopt_grace);
        let evicted = evict_lru_until_under(
            &store,
            &pins,
            &inflight,
            now,
            max_incoming_total_bytes(),
            grace,
            adopt_grace,
        );
        let evicted_local = evict_local_until_under(
            &store,
            &pins,
            &inflight,
            now,
            MAX_LOCAL_INCOMING_BYTES,
            grace,
        );

        if adopted > 0 || tmps > 0 || orphans > 0 || expired > 0 || evicted > 0 || evicted_local > 0
        {
            tracing::info!(
                folded,
                adopted,
                tmps,
                orphans,
                expired,
                evicted,
                evicted_local,
                "blob: periodic housekeeping"
            );
        }
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::collections::HashSet;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "p2pd-blobstore-{tag}-{}",
            crate::util::next_ts()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn id_of(content: &[u8]) -> String {
        crate::util::to_hex(Sha256::digest(content).as_slice())
    }

    /// Write a real blob (bytes + mime) bypassing the network path.
    fn put(store: &BlobStore, content: &[u8]) -> String {
        let id = id_of(content);
        std::fs::write(store.blob_path(&id).unwrap(), content).unwrap();
        std::fs::write(store.mime_path(&id).unwrap(), b"application/octet-stream").unwrap();
        id
    }

    fn pins_of(ids: &[&str]) -> BlobPinSet {
        let dir = tmp_dir("pins");
        let mut store = BlobPinStore::load_or_create(dir.join("blob_pins.json"));
        for id in ids {
            store.set(id, true);
        }
        std::sync::Arc::new(std::sync::Mutex::new(store))
    }

    fn inflight_of(ids: &[&str]) -> InflightSet {
        std::sync::Arc::new(std::sync::Mutex::new(
            ids.iter().map(|s| s.to_string()).collect::<HashSet<_>>(),
        ))
    }

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn meta_roundtrip_pakai_tmp_sendiri_bukan_id_tmp() {
        let store = BlobStore::new(tmp_dir("roundtrip")).unwrap();
        let id = put(&store, b"halo");
        store.stamp(&id, BlobOrigin::Remote, NOW);

        let got = store.get(&id).expect("meta must exist");
        assert_eq!(got.origin, BlobOrigin::Remote);
        assert_eq!(got.received_at, NOW);
        assert_eq!(got.size, 4);
        // Trap in `util::atomic_write`: it would leave or clobber `{id}.tmp`.
        assert!(!store.dir().join(format!("{id}.tmp")).exists());
        assert!(!store.dir().join(format!("{id}.meta.tmp")).exists());
    }

    #[test]
    fn origin_naik_ke_local_tak_pernah_turun() {
        let store = BlobStore::new(tmp_dir("ratchet")).unwrap();
        let id = put(&store, b"byte");

        store.stamp(&id, BlobOrigin::Remote, NOW);
        store.stamp(&id, BlobOrigin::Local, NOW + 1);
        assert_eq!(store.get(&id).unwrap().origin, BlobOrigin::Local);

        // Re-receiving bytes that originated from us must not revoke their immunity.
        store.stamp(&id, BlobOrigin::Remote, NOW + 2);
        assert_eq!(store.get(&id).unwrap().origin, BlobOrigin::Local);
    }

    #[test]
    fn warisan_diadopsi_dgn_mtime_bukan_epoch_nol() {
        let store = BlobStore::new(tmp_dir("warisan")).unwrap();
        let id = put(&store, b"warisan");
        // No `.meta` at all, exactly the pre-feature directory state.
        assert!(store.get(&id).is_none());

        let items = store.all(NOW);
        assert_eq!(items.len(), 1);
        let meta = &items[0].1;
        assert_eq!(meta.origin, BlobOrigin::Unknown);
        // An mtime of 0 would make it 56 years old and TTL would kill it at once.
        assert!(
            !is_expired(meta, NOW, DEFAULT_BLOB_TTL_SECS),
            "legacy blob must not expire immediately"
        );
    }

    #[test]
    fn warisan_kebal_lru_selama_adopt_grace() {
        let store = BlobStore::new(tmp_dir("adopt")).unwrap();
        let id = put(&store, b"artifact lama");
        assert_eq!(store.adopt_legacy(NOW), 1);
        assert_eq!(store.adopt_legacy(NOW), 0, "adoption must be idempotent");

        let meta = store.get(&id).unwrap();
        assert_eq!(meta.adopted_at, Some(NOW));
        // With no adopt grace it is already sweepable (grace 0, age 0 passes the threshold).
        assert!(!is_evictable(&meta, NOW, 0, DEFAULT_BLOB_ADOPT_GRACE_MS, false, false));
        assert!(is_evictable(
            &meta,
            NOW + DEFAULT_BLOB_ADOPT_GRACE_MS + 1,
            0,
            DEFAULT_BLOB_ADOPT_GRACE_MS,
            false,
            false
        ));
    }

    #[test]
    fn evict_lru_melewati_local_pinned_inflight_dan_grace() {
        let store = BlobStore::new(tmp_dir("kebal")).unwrap();
        let lokal = put(&store, b"punya kita sendiri");
        let terpin = put(&store, b"artifact rilis");
        let sibuk = put(&store, b"sedang mendarat");
        let muda = put(&store, b"baru saja tiba");
        let tua = put(&store, b"lampiran lama yang tak dibuka");

        store.stamp(&lokal, BlobOrigin::Local, NOW - 1_000_000);
        store.stamp(&terpin, BlobOrigin::Remote, NOW - 1_000_000);
        store.stamp(&sibuk, BlobOrigin::Remote, NOW - 1_000_000);
        store.stamp(&muda, BlobOrigin::Remote, NOW);
        store.stamp(&tua, BlobOrigin::Remote, NOW - 1_000_000);

        let pins = pins_of(&[&terpin]);
        let inflight = inflight_of(&[&sibuk]);
        // cap 0 = remove everything removable, exercising all four immunities at once.
        let n = evict_lru_until_under(&store, &pins, &inflight, NOW, 0, 60_000, 0);

        assert_eq!(n, 1, "only the old non-immune blob may be removed");
        assert!(!store.blob_path(&tua).unwrap().exists());
        for id in [&lokal, &terpin, &sibuk, &muda] {
            assert!(store.blob_path(id).unwrap().exists(), "id {id} must survive");
        }
    }

    #[test]
    fn evict_lru_urut_last_access_bukan_received_at() {
        let store = BlobStore::new(tmp_dir("urut")).unwrap();
        let lama_tapi_dibuka = put(&store, b"foto lama yang masih sering dilihat");
        let baru_tapi_didiamkan = put(&store, b"foto agak baru yang tak pernah dibuka");

        store.stamp(&lama_tapi_dibuka, BlobOrigin::Remote, NOW - 9_000_000);
        store.stamp(&baru_tapi_didiamkan, BlobOrigin::Remote, NOW - 5_000_000);
        // A touch moves the old one up the queue.
        store.fold_access(&HashMap::from([(lama_tapi_dibuka.clone(), NOW - 1_000)]));

        let pins = pins_of(&[]);
        let inflight = inflight_of(&[]);
        // A cap just below the total forces exactly ONE eviction, so the order is what gets tested.
        let cap = store.total_disk_bytes() - 1;
        assert_eq!(
            evict_lru_until_under(&store, &pins, &inflight, NOW, cap, 0, 0),
            1
        );

        assert!(store.blob_path(&lama_tapi_dibuka).unwrap().exists());
        assert!(!store.blob_path(&baru_tapi_didiamkan).unwrap().exists());
    }

    #[test]
    fn sweep_expired_hormati_pin_dan_ttl_nol_mematikan() {
        let store = BlobStore::new(tmp_dir("ttl")).unwrap();
        let basi = put(&store, b"sudah lewat ttl");
        let basi_terpin = put(&store, b"lewat ttl tapi dipin");
        store.stamp(&basi, BlobOrigin::Remote, NOW - 400 * 24 * 3600 * 1000);
        store.stamp(&basi_terpin, BlobOrigin::Remote, NOW - 400 * 24 * 3600 * 1000);

        let pins = pins_of(&[&basi_terpin]);
        let inflight = inflight_of(&[]);

        // ttl_secs = 0 disables TTL, nothing is swept.
        assert_eq!(sweep_expired(&store, &pins, &inflight, NOW, 0, 0, 0), 0);
        assert!(store.blob_path(&basi).unwrap().exists());

        assert_eq!(
            sweep_expired(&store, &pins, &inflight, NOW, DEFAULT_BLOB_TTL_SECS, 0, 0),
            1
        );
        assert!(!store.blob_path(&basi).unwrap().exists());
        assert!(store.blob_path(&basi_terpin).unwrap().exists());
    }

    #[test]
    fn remove_menghapus_mime_dan_meta_tanpa_yatim() {
        let store = BlobStore::new(tmp_dir("remove")).unwrap();
        let id = put(&store, b"tiga berkas");
        store.stamp(&id, BlobOrigin::Remote, NOW);

        store.remove(&id);
        assert!(!store.blob_path(&id).unwrap().exists());
        assert!(!store.mime_path(&id).unwrap().exists());
        assert!(!store.meta_path(&id).unwrap().exists());
        assert_eq!(std::fs::read_dir(store.dir()).unwrap().count(), 0);
    }

    #[test]
    fn sweep_orphan_sidecars_membuang_mime_tanpa_blob() {
        let store = BlobStore::new(tmp_dir("yatim")).unwrap();
        let hidup = put(&store, b"masih ada byte-nya");
        store.stamp(&hidup, BlobOrigin::Remote, NOW);
        // Orphan like this can already occur: `send_blob` writes `.mime` without checking the blob write.
        let yatim = id_of(b"byte yang tak pernah mendarat");
        std::fs::write(store.mime_path(&yatim).unwrap(), b"image/png").unwrap();

        assert_eq!(sweep_orphan_sidecars(store.dir()), 1);
        assert!(!store.mime_path(&yatim).unwrap().exists());
        assert!(store.mime_path(&hidup).unwrap().exists());
        assert!(store.meta_path(&hidup).unwrap().exists());
    }

    #[test]
    fn plafon_lokal_terpisah_mencegah_evict_churn() {
        let store = BlobStore::new(tmp_dir("churn")).unwrap();
        let mut lokal = Vec::new();
        for i in 0..5u8 {
            let id = put(&store, &[i; 4096]);
            store.stamp(&id, BlobOrigin::Local, NOW - 10_000_000);
            lokal.push(id);
        }
        let asing = put(&store, b"punya orang");
        store.stamp(&asing, BlobOrigin::Remote, NOW - 10_000_000);

        let pins = pins_of(&[]);
        let inflight = inflight_of(&[]);

        // Plain LRU can only evict foreign blobs, leaving the total above cap; without a separate local cap the sweeper churns every tick.
        evict_lru_until_under(&store, &pins, &inflight, NOW, 1024, 0, 0);
        assert!(!store.blob_path(&asing).unwrap().exists());
        assert_eq!(store.all(NOW).len(), 5, "five local blobs are still LRU-immune");

        // The local cap brings it down, oldest first.
        let n = evict_local_until_under(&store, &pins, &inflight, NOW, 8192, 0);
        assert_eq!(n, 3, "5x4096 must drop to <=8192");
        assert_eq!(store.status(NOW).2, 8192);
    }

    #[test]
    fn total_disk_bytes_menghitung_sidecar_dan_tmp() {
        let store = BlobStore::new(tmp_dir("jujur")).unwrap();
        let id = put(&store, &[7u8; 1000]);
        store.stamp(&id, BlobOrigin::Remote, NOW);
        std::fs::write(store.dir().join("999.tmp"), [0u8; 500]).unwrap();

        let total = store.total_disk_bytes();
        assert!(
            total > 1500,
            "quota must count sidecars and tmp too, got {total}"
        );
        assert_eq!(store.all(NOW).len(), 1, "tmp is not a blob");
    }

    #[test]
    fn aritmetika_ambang_raksasa_tak_membungkus() {
        // The release profile has no overflow-checks: a wrapping `lru_key + grace` would pass a blob that should be immune.
        let meta = BlobMeta {
            origin: BlobOrigin::Remote,
            received_at: i64::MAX - 10,
            last_access: i64::MAX - 10,
            size: u64::MAX,
            adopted_at: None,
        };
        assert!(!is_evictable(&meta, NOW, i64::MAX, 0, false, false));
        assert!(!is_expired(&meta, NOW, u64::MAX));
    }

    #[test]
    fn sweep_stale_tmp_menyapu_pull_dan_custody_tmp_tapi_bukan_meta() {
        let store = BlobStore::new(tmp_dir("tmp")).unwrap();
        let id = put(&store, b"blob asli");
        store.stamp(&id, BlobOrigin::Remote, NOW);
        for name in ["111.tmp", "222.pull.tmp", "333.custody.tmp"] {
            std::fs::write(store.dir().join(name), b"sisa").unwrap();
        }

        // `now` far in the future makes every tmp stale.
        let n = sweep_stale_tmp(store.dir(), NOW * 2, 3_600_000);
        assert_eq!(n, 3);
        assert!(store.blob_path(&id).unwrap().exists());
        assert!(store.meta_path(&id).unwrap().exists());
        assert!(store.mime_path(&id).unwrap().exists());
    }

    #[test]
    fn blob_pin_store_persist_dan_cabut() {
        let dir = tmp_dir("pinfile");
        let path = dir.join("blob_pins.json");
        let id = id_of(b"artifact");

        let mut store = BlobPinStore::load_or_create(path.clone());
        assert!(store.set(&id, true));
        assert!(!store.set(&id, true), "re-pinning is not a change");
        assert!(store.contains(&id));

        let reloaded = BlobPinStore::load_or_create(path.clone());
        assert_eq!(reloaded.list(), vec![id.clone()]);

        let mut store = BlobPinStore::load_or_create(path.clone());
        assert!(store.set(&id, false));
        assert_eq!(BlobPinStore::load_or_create(path).len(), 0);
    }

    #[test]
    fn pin_menolak_id_tak_valid() {
        let dir = tmp_dir("pinvalid");
        let mut store = BlobPinStore::load_or_create(dir.join("blob_pins.json"));
        assert!(!store.set("../../etc/passwd", true));
        assert!(!store.set("123", true));
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn peta_akses_dibatasi_dan_membuang_yang_tertua() {
        let map: AtimeMap = std::sync::Arc::new(std::sync::Mutex::new(HashMap::new()));
        for i in 0..(MAX_ATIME_ENTRIES + 10) {
            note_access(&map, &id_of(&i.to_le_bytes()), NOW + i as i64);
        }
        let drained = drain_access(&map);
        assert_eq!(drained.len(), MAX_ATIME_ENTRIES, "map must not grow unbounded");
        assert!(drain_access(&map).is_empty(), "drain must empty the map");
        // The oldest is dropped, so the freshest touch must survive.
        let terbaru = id_of(&(MAX_ATIME_ENTRIES + 9).to_le_bytes());
        assert!(drained.contains_key(&terbaru));
    }
}
