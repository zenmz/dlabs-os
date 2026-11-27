//! Per-contact liveness evidence: a LOCAL observation of this node only, never CRDT-synced (like `pins.rs`/`trust.rs`/`local_names.rs`).
//! Hide only what is PROVEN dead (`fail_streak` is a mandatory conjunct in `is_stale`), never what merely lacks proof of life.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::state::Node;
use crate::util::{atomic_write, now_ms};

/// Default liveness TTL — 24 hours.
const DEFAULT_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// Default grace period since a contact was FIRST seen, before it may be judged — 6 hours.
const DEFAULT_GRACE_MS: i64 = 6 * 60 * 60 * 1000;
/// Consecutive reach failures before a contact is considered dead.
const DEFAULT_FAIL_STREAK: u32 = 3;
/// Default Dust GC TTL for previously-alive contacts — 14 days.
const DEFAULT_GC_TTL_MS: i64 = 14 * 24 * 60 * 60 * 1000;
/// Default Dust GC TTL for contacts never seen alive (`last_ok_ms == 0`) — 48 hours.
const DEFAULT_GC_NEVER_OK_MS: i64 = 48 * 60 * 60 * 1000;
/// Consecutive reach failures before a dead contact is eligible for Dust GC.
const DEFAULT_GC_FAIL_STREAK: u32 = 10;
/// `mark_alive` from hot paths is coalesced: at most one write per peer every 30 seconds.
const COALESCE_MS: i64 = 30_000;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct LivenessEntry {
    /// When this endpoint_id was FIRST seen in the directory.
    #[serde(default)]
    pub(crate) first_seen_ms: i64,
    /// When we LAST had proof the peer is alive (0 = never).
    #[serde(default)]
    pub(crate) last_ok_ms: i64,
    /// When we LAST tried to prove it (success or failure); the round-robin sweep key.
    #[serde(default)]
    pub(crate) last_probe_ms: i64,
    /// CONSECUTIVE reach failures; reset to zero by any proof of life.
    #[serde(default)]
    pub(crate) fail_streak: u32,
}

#[derive(Serialize, Deserialize, Default)]
struct LivenessFile {
    #[serde(default)]
    peers: BTreeMap<String, LivenessEntry>,
}

/// Hiding & Dust GC policy: read ONCE from env at boot, `Copy`, no Mutex.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LivenessPolicy {
    pub(crate) ttl_ms: i64,
    pub(crate) grace_ms: i64,
    pub(crate) fail_streak_min: u32,
    /// Kill switch. `false` = keep collecting evidence but hide nothing.
    pub(crate) hide_enabled: bool,
    /// Dust GC kill switch. `false` = never auto-delete contacts.
    pub(crate) gc_enabled: bool,
    /// Dust GC TTL for contacts that were previously reachable (`last_ok_ms > 0`).
    pub(crate) gc_ttl_ms: i64,
    /// Dust GC TTL for contacts never seen alive (`last_ok_ms == 0`), measured from `first_seen_ms`.
    pub(crate) gc_never_ok_ms: i64,
    /// Minimum consecutive failures required before Dust GC can delete a contact.
    pub(crate) gc_fail_streak_min: u32,
}

impl Default for LivenessPolicy {
    fn default() -> Self {
        Self {
            ttl_ms: DEFAULT_TTL_MS,
            grace_ms: DEFAULT_GRACE_MS,
            fail_streak_min: DEFAULT_FAIL_STREAK,
            hide_enabled: true,
            gc_enabled: true,
            gc_ttl_ms: DEFAULT_GC_TTL_MS,
            gc_never_ok_ms: DEFAULT_GC_NEVER_OK_MS,
            gc_fail_streak_min: DEFAULT_GC_FAIL_STREAK,
        }
    }
}

impl LivenessPolicy {
    /// Thresholds come from ENV, not `config.json`: Laravel's `writeDaemonConfig()` rewrites that file with exactly four keys.
    pub(crate) fn from_env() -> Self {
        fn env_i64(key: &str, default: i64) -> i64 {
            std::env::var(key)
                .ok()
                .and_then(|v| v.trim().parse::<i64>().ok())
                .filter(|v| *v >= 0)
                .unwrap_or(default)
        }
        fn env_bool(key: &str, default: bool) -> bool {
            match std::env::var(key).as_deref().map(str::trim) {
                Ok("0") | Ok("false") | Ok("no") => false,
                Ok("1") | Ok("true") | Ok("yes") => true,
                _ => default,
            }
        }
        let d = Self::default();
        Self {
            ttl_ms: env_i64("P2P_LIVENESS_TTL_MS", d.ttl_ms),
            grace_ms: env_i64("P2P_LIVENESS_GRACE_MS", d.grace_ms),
            fail_streak_min: env_i64("P2P_LIVENESS_FAIL_STREAK", d.fail_streak_min as i64).max(1)
                as u32,
            hide_enabled: env_bool("P2P_LIVENESS_HIDE", d.hide_enabled),
            gc_enabled: env_bool("P2P_GC_ENABLED", d.gc_enabled),
            gc_ttl_ms: env_i64("P2P_GC_TTL_MS", d.gc_ttl_ms),
            gc_never_ok_ms: env_i64("P2P_GC_NEVER_OK_MS", d.gc_never_ok_ms),
            gc_fail_streak_min: env_i64("P2P_GC_FAIL_STREAK", d.gc_fail_streak_min as i64).max(1)
                as u32,
        }
    }
}

/// Core predicate, a PURE function; a missing entry (`None`) is still in grace, so it shows.
pub(crate) fn is_stale(entry: Option<&LivenessEntry>, now: i64, policy: LivenessPolicy) -> bool {
    let Some(e) = entry else { return false };
    let sudah_lewat_grace =
        e.first_seen_ms > 0 && now.saturating_sub(e.first_seen_ms) > policy.grace_ms;
    let bukti_hidup_segar =
        e.last_ok_ms > 0 && now.saturating_sub(e.last_ok_ms) <= policy.ttl_ms;
    let terbukti_mati = e.fail_streak >= policy.fail_streak_min;
    sudah_lewat_grace && !bukti_hidup_segar && terbukti_mati
}

/// Dust GC predicate, a PURE function; callers still enforce exemptions (self, online, pinned, local_name).
pub(crate) fn is_gc_eligible(
    entry: Option<&LivenessEntry>,
    now: i64,
    policy: LivenessPolicy,
) -> bool {
    if !policy.gc_enabled {
        return false;
    }
    let Some(e) = entry else { return false };
    if e.fail_streak < policy.gc_fail_streak_min {
        return false;
    }
    if e.last_ok_ms > 0 {
        now.saturating_sub(e.last_ok_ms) > policy.gc_ttl_ms
    } else {
        e.first_seen_ms > 0 && now.saturating_sub(e.first_seen_ms) > policy.gc_never_ok_ms
    }
}

pub(crate) struct LivenessStore {
    path: PathBuf,
    data: LivenessFile,
    dirty: bool,
}

impl LivenessStore {
    pub(crate) fn load_or_create(path: &Path) -> Self {
        let data = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            data,
            dirty: false,
        }
    }

    /// Records proof of life, coalesced by `COALESCE_MS`; returns `true` if state changed.
    pub(crate) fn mark_alive(&mut self, id: &str, now: i64) -> bool {
        let e = self.data.peers.entry(id.to_string()).or_default();
        if e.first_seen_ms == 0 {
            e.first_seen_ms = now;
        }
        // `last_ok_ms > 0` is required: a new entry (last_ok 0) must not count as "just recorded", or a peer's FIRST proof is lost.
        if e.last_ok_ms > 0 && e.fail_streak == 0 && now.saturating_sub(e.last_ok_ms) < COALESCE_MS
        {
            return false; // just recorded, no failure to clear
        }
        e.last_ok_ms = now;
        e.last_probe_ms = now;
        e.fail_streak = 0;
        self.dirty = true;
        true
    }

    /// Records a reach failure; `last_ok_ms` is untouched, so old proof of life still counts within TTL.
    pub(crate) fn mark_fail(&mut self, id: &str, now: i64) {
        let e = self.data.peers.entry(id.to_string()).or_default();
        if e.first_seen_ms == 0 {
            e.first_seen_ms = now;
        }
        e.last_probe_ms = now;
        e.fail_streak = e.fail_streak.saturating_add(1);
        self.dirty = true;
    }

    /// Seeds `first_seen_ms` for contacts without an entry; call ONLY from the maintenance tick, never a GET handler (it would write disk).
    pub(crate) fn seed_known(&mut self, ids: &[String], now: i64) {
        for id in ids {
            if !self.data.peers.contains_key(id) {
                self.data.peers.insert(
                    id.clone(),
                    LivenessEntry {
                        first_seen_ms: now,
                        ..Default::default()
                    },
                );
                self.dirty = true;
            }
        }
    }

    /// Drops entries for contacts no longer in the directory, keeping the file bounded.
    pub(crate) fn retain_known(&mut self, known: &BTreeSet<String>) {
        let before = self.data.peers.len();
        self.data.peers.retain(|id, _| known.contains(id));
        if self.data.peers.len() != before {
            self.dirty = true;
        }
    }

    pub(crate) fn forget(&mut self, id: &str) {
        if self.data.peers.remove(id).is_some() {
            self.dirty = true;
        }
    }

    /// Next probe targets, least recently touched first (deterministic round-robin); random sampling would take too many ticks to cover every contact.
    pub(crate) fn probe_targets(&self, candidates: &[String], batch: usize) -> Vec<String> {
        let mut v: Vec<(i64, &String)> = candidates
            .iter()
            .map(|id| {
                (
                    self.data.peers.get(id).map(|e| e.last_probe_ms).unwrap_or(0),
                    id,
                )
            })
            .collect();
        v.sort_by_key(|(ts, id)| (*ts, (*id).clone()));
        v.into_iter().take(batch).map(|(_, id)| id.clone()).collect()
    }

    pub(crate) fn snapshot(&self) -> BTreeMap<String, LivenessEntry> {
        self.data.peers.clone()
    }

    /// Writes to disk if changed; compact `to_vec` since the file can be as large as the contact directory.
    pub(crate) fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        atomic_write(&self.path, &serde_json::to_vec(&self.data)?).context("write liveness.json")?;
        self.dirty = false;
        Ok(())
    }
}

// LOCK RULE: `liveness` is a LEAF lock: take it last and hold no other lock; call `mark_alive` outside the `contacts` and `online_peers` guards.

/// Records proof of life for `id`: lock, mark, release; persistence is deferred to `flush()` in the maintenance tick.
pub(crate) async fn mark_alive(node: &Node, id: &str) {
    if id.is_empty() || id == node.self_id {
        return;
    }
    node.liveness.lock().await.mark_alive(id, now_ms());
}

/// Records a reach failure for `id`.
pub(crate) async fn mark_fail(node: &Node, id: &str) {
    if id.is_empty() || id == node.self_id {
        return;
    }
    node.liveness.lock().await.mark_fail(id, now_ms());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> LivenessPolicy {
        LivenessPolicy {
            ttl_ms: 1_000,
            grace_ms: 1_000,
            fail_streak_min: 2,
            hide_enabled: true,
            gc_enabled: true,
            gc_ttl_ms: 10_000,
            gc_never_ok_ms: 3_000,
            gc_fail_streak_min: 5,
        }
    }

    #[test]
    fn absent_entry_always_shown() {
        assert!(!is_stale(None, 999_999, policy()));
    }

    #[test]
    fn within_grace_never_stale() {
        let e = LivenessEntry {
            first_seen_ms: 1_000,
            last_ok_ms: 0,
            last_probe_ms: 1_500,
            fail_streak: 9,
        };
        // now - first_seen = 500 <= grace 1000 → still in grace even though clearly unresponsive.
        assert!(!is_stale(Some(&e), 1_500, policy()));
    }

    #[test]
    fn fresh_liveness_proof_beats_fail_streak() {
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 10_000,
            last_probe_ms: 10_500,
            fail_streak: 9,
        };
        assert!(!is_stale(Some(&e), 10_500, policy()));
    }

    #[test]
    fn without_death_proof_positive_still_shown() {
        // Past grace, no proof of life, but never failed (not probed yet).
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 0,
            last_probe_ms: 0,
            fail_streak: 0,
        };
        assert!(!is_stale(Some(&e), 100_000, policy()));
        // fail_streak still below the threshold.
        let e = LivenessEntry { fail_streak: 1, ..e };
        assert!(!is_stale(Some(&e), 100_000, policy()));
    }

    #[test]
    fn stale_only_when_all_conditions_met() {
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 1_000,
            last_probe_ms: 90_000,
            fail_streak: 2,
        };
        assert!(is_stale(Some(&e), 100_000, policy()));
    }

    #[test]
    fn mark_alive_resets_fail_streak() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_fail("a", 1_000);
        s.mark_fail("a", 2_000);
        assert_eq!(s.snapshot()["a"].fail_streak, 2);
        assert!(s.mark_alive("a", 3_000));
        let e = s.snapshot()["a"];
        assert_eq!(e.fail_streak, 0);
        assert_eq!(e.last_ok_ms, 3_000);
        assert_eq!(e.first_seen_ms, 1_000, "first_seen must not shift");
    }

    #[test]
    fn mark_alive_coalesced_when_healthy() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        assert!(s.mark_alive("a", 100_000));
        assert!(!s.mark_alive("a", 100_001), "koalesir dalam COALESCE_MS");
        assert!(s.mark_alive("a", 100_000 + COALESCE_MS));
    }

    #[test]
    fn seed_known_idempotent_and_no_overwrite() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_alive("a", 1_000);
        s.seed_known(&["a".into(), "b".into()], 5_000);
        s.seed_known(&["a".into(), "b".into()], 9_000);
        assert_eq!(s.snapshot()["a"].first_seen_ms, 1_000);
        assert_eq!(s.snapshot()["b"].first_seen_ms, 5_000);
        assert_eq!(s.snapshot().len(), 2);
    }

    #[test]
    fn retain_known_prunes() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.seed_known(&["a".into(), "b".into(), "c".into()], 1_000);
        s.retain_known(&BTreeSet::from(["a".to_string(), "c".to_string()]));
        let snap = s.snapshot();
        assert!(snap.contains_key("a") && snap.contains_key("c") && !snap.contains_key("b"));
    }

    #[test]
    fn probe_targets_least_recently_touched_first() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_alive("baru", 9_000);
        s.mark_alive("lama", 1_000);
        // "belum-pernah" has no entry → last_probe 0 → first.
        let t = s.probe_targets(
            &["baru".into(), "lama".into(), "belum-pernah".into()],
            2,
        );
        assert_eq!(t, vec!["belum-pernah".to_string(), "lama".to_string()]);
    }

    #[test]
    fn policy_env_default_conservative() {
        let p = LivenessPolicy::default();
        assert_eq!(p.ttl_ms, 24 * 60 * 60 * 1000);
        assert!(p.hide_enabled);
        assert!(p.gc_enabled);
        assert_eq!(p.gc_ttl_ms, 14 * 24 * 60 * 60 * 1000);
        assert_eq!(p.gc_never_ok_ms, 48 * 60 * 60 * 1000);
        assert_eq!(p.gc_fail_streak_min, 10);
    }

    #[test]
    fn gc_disabled_never_eligible() {
        let mut p = policy();
        p.gc_enabled = false;
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 0,
            last_probe_ms: 99_999,
            fail_streak: 99,
        };
        assert!(!is_gc_eligible(Some(&e), 100_000, p));
    }

    #[test]
    fn gc_requires_min_fail_streak() {
        let p = policy();
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 0,
            last_probe_ms: 99_999,
            fail_streak: 4, // below gc_fail_streak_min (5)
        };
        assert!(!is_gc_eligible(Some(&e), 100_000, p));
    }

    #[test]
    fn gc_never_ok_respects_ttl() {
        let p = policy();
        let e = LivenessEntry {
            first_seen_ms: 1_000,
            last_ok_ms: 0,
            last_probe_ms: 3_500,
            fail_streak: 5,
        };
        // 4_000 - 1_000 = 3_000 <= gc_never_ok_ms (3_000) -> not yet
        assert!(!is_gc_eligible(Some(&e), 4_000, p));
        // 4_001 - 1_000 = 3_001 > 3_000 -> eligible
        assert!(is_gc_eligible(Some(&e), 4_001, p));
    }

    #[test]
    fn gc_was_alive_respects_ttl() {
        let p = policy();
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 5_000,
            last_probe_ms: 15_000,
            fail_streak: 5,
        };
        // 15_000 - 5_000 = 10_000 <= gc_ttl_ms (10_000) -> not yet
        assert!(!is_gc_eligible(Some(&e), 15_000, p));
        // 15_001 - 5_000 = 10_001 > 10_000 -> eligible
        assert!(is_gc_eligible(Some(&e), 15_001, p));
    }
}
