//! Tiny gossip poke: "something new on this topic, pull it yourself", for payloads too large for the gossip frame.
//! Pokes are unsigned, so every receiver-side decision is bounded (age, dedupe, debounce, dial budget).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Wire marker; `D` (0x44) is neither `0x85` (automerge chunk magic) nor `{`.
const MAGIC: &[u8] = b"DLSENT1\n";

/// Parse ceiling, far below `GOSSIP_PAYLOAD_LIMIT`.
pub(crate) const SENTINEL_MAX: usize = 512;

/// Poke age limit: plumtree may deliver late copies and a freshly woken node must not chase old news.
const SENTINEL_TTL_MS: i64 = 60_000;

/// One pull covers every change in this window: merge-sync/feed-sync always pull the full current state.
pub(crate) const PULL_DEBOUNCE_MS: i64 = 3_000;

/// Random delay before pulling, so N-1 receivers do not hit the writer at once.
pub(crate) const PULL_JITTER_MS: u64 = 1_500;

/// WRITER-side brake: a write burst must not become a poke burst.
pub(crate) const EMIT_MIN_GAP_MS: i64 = 1_000;

/// Delay before pull attempts 2, 3 and 4; the last one is deliberately redirected to another peer.
pub(crate) const PULL_RETRY_BACKOFF_MS: [u64; 3] = [2_000, 8_000, 30_000];

/// Attempt index redirected to ANOTHER peer (0-based: the 4th attempt).
pub(crate) const PERCOBAAN_PEER_LAIN: usize = 3;

/// Cap on dial cost a poke can cause, per node and blind to who delivered it; pokes are unsigned so this bounds abuse.
pub(crate) const SENTINEL_DIAL_BURST: u32 = 8;
const SENTINEL_DIAL_REFILL_MS: i64 = 3_000;

/// Cap on in-memory bookkeeping entries (same pattern as `MAX_ATIME_ENTRIES` in blob_store).
const MAX_STATE_ENTRIES: usize = 4096;

/// Topic mode as on the wire; a short string for readable logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SentinelMode {
    #[serde(rename = "doc")]
    Doc,
    #[serde(rename = "feed")]
    Feed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Sentinel {
    /// Wire version; receivers reject unknown ones instead of guessing.
    pub(crate) v: u8,
    pub(crate) m: SentinelMode,
    /// Topic hex, validated against the receiving topic reader.
    pub(crate) t: String,
    /// The WRITER's endpoint_id; `msg.delivered_from` is only the plumtree forwarder, not the payload holder.
    pub(crate) f: String,
    /// Generation marker (16 hex), used to drop duplicate copies without dialing.
    pub(crate) g: String,
    pub(crate) ts: i64,
}

pub(crate) fn is_sentinel(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

pub(crate) fn encode(mode: SentinelMode, topic: &str, from: &str, gen: &str, now_ms: i64) -> Vec<u8> {
    let s = Sentinel {
        v: 1,
        m: mode,
        t: topic.to_string(),
        f: from.to_string(),
        g: gen.chars().take(16).collect(),
        ts: now_ms,
    };
    let mut out = Vec::with_capacity(SENTINEL_MAX);
    out.extend_from_slice(MAGIC);
    // Serialization cannot fail (scalar/String fields); an empty envelope beats panicking on the write path.
    out.extend_from_slice(&serde_json::to_vec(&s).unwrap_or_default());
    out
}

/// Parse plus every rejection decidable without node state; `mode`/`topic` come from the local reader.
pub(crate) fn parse(bytes: &[u8], mode: SentinelMode, topic: &str, now_ms: i64) -> Option<Sentinel> {
    if !is_sentinel(bytes) || bytes.len() > SENTINEL_MAX {
        return None;
    }
    let s: Sentinel = serde_json::from_slice(&bytes[MAGIC.len()..]).ok()?;
    if s.v != 1 || s.m != mode || s.t != topic {
        return None;
    }
    if s.f.len() != 64 || !s.f.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    // Future stamps are as suspect as stale ones: a far-future stamp would keep a debounce entry from ever expiring.
    if (now_ms - s.ts).abs() > SENTINEL_TTL_MS {
        return None;
    }
    Some(s)
}

/// Poke bookkeeping: what we have seen and when we last pulled or broadcast.
pub(crate) struct SentinelState {
    /// `(topic, from)` -> last generation pulled or seen.
    seen: HashMap<(String, String), String>,
    /// `(topic, from)` -> when we last dialed that writer for that topic.
    pulled_at: HashMap<(String, String), i64>,
    /// `(topic, from)` -> (generation, scheduled time) of a DEFERRED pull, so throttled pokes are not lost and one schedule lives per pair.
    /// The timestamp lets `prune` evict the oldest, not an arbitrary key.
    pending: HashMap<(String, String), (String, i64)>,
    /// `(topic, from)` with a pull IN PROGRESS (incl. retry backoff); the only mutual exclusion, since `seen`+`pulled_at` can be pruned mid-dial.
    inflight: HashSet<(String, String)>,
    /// `(topic, from, gen)` -> failed attempts so far; keyed by generation so a new generation gets its own budget.
    attempts: HashMap<(String, String, String), usize>,
    /// `topic` -> when WE last broadcast a poke.
    emitted_at: HashMap<String, i64>,
    /// `topic` -> generation owed a broadcast because of the writer-side brake.
    emit_owed: HashMap<String, String>,
    /// Poke->dial token bucket (see `SENTINEL_DIAL_BURST`).
    tokens: u32,
    /// When a token was last added; `None` = never used (bucket full).
    token_at: Option<i64>,
}

impl Default for SentinelState {
    fn default() -> Self {
        Self {
            seen: HashMap::new(),
            pulled_at: HashMap::new(),
            pending: HashMap::new(),
            inflight: HashSet::new(),
            attempts: HashMap::new(),
            emitted_at: HashMap::new(),
            emit_owed: HashMap::new(),
            tokens: SENTINEL_DIAL_BURST,
            token_at: None,
        }
    }
}

/// What a deferred pull does when its turn comes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LanjutTarik {
    /// Start pulling this generation now.
    Mulai(String),
    /// Token bucket empty: wait this many ms and ask again; NOT a cancellation.
    Tunggu(u64),
}

/// Plan for the next attempt after a failed pull.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RencanaUlang {
    pub(crate) jeda_ms: u64,
    /// Index of the next attempt (0-based); `PERCOBAAN_PEER_LAIN` = redirect target.
    pub(crate) percobaan: usize,
    /// Generation to pull; may be NEWER than the one that just failed.
    pub(crate) gen: String,
}

/// Pull decision; `Nanti` carries the delay in ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PullDecision {
    Sekarang,
    Nanti(u64),
    Lewati,
}

/// Broadcast decision, same pattern: throttled means scheduled, not dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmitDecision {
    Sekarang,
    Nanti(u64),
    Lewati,
}

impl SentinelState {
    /// Decide what to do with one poke.
    /// No layer may drop a poke without a trace: a lost pull self-heals on the next write, so only the LAST write before silence is ever lost, and the kernel has no periodic anti-entropy.
    /// 1. same generation already pulled -> `Lewati`, no dial;
    /// 2. a deferred pull exists -> record newest generation, `Lewati`;
    /// 3. a pull is running -> record generation, `Lewati` (`sukses_tarik` picks it up);
    /// 4. pulled from that writer recently -> `Nanti(rest of window)`;
    /// 5. dial token bucket empty -> `Nanti(refill time)`;
    /// 6. otherwise `Sekarang`.
    pub(crate) fn decide_pull(
        &mut self,
        topic: &str,
        from: &str,
        gen: &str,
        now_ms: i64,
    ) -> PullDecision {
        let key = (topic.to_string(), from.to_string());
        if self.seen.get(&key).is_some_and(|g| g == gen) {
            return PullDecision::Lewati;
        }
        // Mutual exclusion FIRST: while a retry chain lives `pulled_at` may be stale, and a new poke would otherwise start a second chain.
        if self.inflight.contains(&key) {
            self.catat_tertunda(key, gen, now_ms);
            return PullDecision::Lewati;
        }
        if self.pending.contains_key(&key) {
            // The existing schedule pulls the CURRENT state, so only update its generation; keep the timestamp so back-to-back pokes cannot push it back forever.
            self.catat_tertunda(key, gen, now_ms);
            return PullDecision::Lewati;
        }
        if let Some(last) = self.pulled_at.get(&key) {
            let lewat = now_ms - *last;
            if lewat < PULL_DEBOUNCE_MS {
                self.catat_tertunda(key, gen, now_ms);
                self.prune();
                return PullDecision::Nanti((PULL_DEBOUNCE_MS - lewat) as u64);
            }
        }
        if let Err(sisa) = self.ambil_token(now_ms) {
            self.catat_tertunda(key, gen, now_ms);
            self.prune();
            return PullDecision::Nanti(sisa);
        }
        self.mulai(key, gen, now_ms);
        self.prune();
        PullDecision::Sekarang
    }

    /// Called by a DEFERRED pull when its turn comes.
    /// `gen_cadangan` is used if `pending` was pruned; stopping on a pruned entry would silently drop the poke, since `inflight` guards against other tasks.
    pub(crate) fn lanjutkan_tertunda(
        &mut self,
        topic: &str,
        from: &str,
        gen_cadangan: &str,
        now_ms: i64,
    ) -> LanjutTarik {
        let key = (topic.to_string(), from.to_string());
        let gen = self
            .pending
            .remove(&key)
            .map(|(g, _)| g)
            .unwrap_or_else(|| gen_cadangan.to_string());
        if let Err(sisa) = self.ambil_token(now_ms) {
            // Bucket empty: return the schedule intact and tell the caller to ask again.
            self.catat_tertunda(key, &gen, now_ms);
            return LanjutTarik::Tunggu(sisa);
        }
        self.mulai(key, &gen, now_ms);
        LanjutTarik::Mulai(gen)
    }

    /// Pull failed or timed out. Returns the next attempt plan, or `None` if this generation's budget is spent and nothing newer waits.
    /// `pending` uses `or_insert` so an older generation never overwrites a newer one; `pulled_at` is updated, not removed; on budget exhaustion `pending` is dropped only if it holds the same generation.
    pub(crate) fn gagal_tarik(
        &mut self,
        topic: &str,
        from: &str,
        gen: &str,
        now_ms: i64,
    ) -> Option<RencanaUlang> {
        let key = (topic.to_string(), from.to_string());
        let kunci_gen = (topic.to_string(), from.to_string(), gen.to_string());
        self.seen.remove(&key);
        self.pulled_at.insert(key.clone(), now_ms);

        let gagal = self.attempts.entry(kunci_gen.clone()).or_insert(0);
        *gagal += 1;
        let percobaan = *gagal;

        // A newer generation is waiting: the chain continues for it with its own attempt budget.
        if let Some((g, _)) = self.pending.get(&key) {
            if g != gen {
                let g = g.clone();
                self.attempts.remove(&kunci_gen);
                return Some(RencanaUlang {
                    jeda_ms: PULL_RETRY_BACKOFF_MS[0],
                    percobaan: 0,
                    gen: g,
                });
            }
        }

        match PULL_RETRY_BACKOFF_MS.get(percobaan - 1) {
            Some(jeda) => {
                self.pending
                    .entry(key)
                    .or_insert_with(|| (gen.to_string(), now_ms));
                Some(RencanaUlang {
                    jeda_ms: *jeda,
                    percobaan,
                    gen: gen.to_string(),
                })
            }
            None => {
                // Budget spent and nothing newer: release everything so future pokes start clean.
                self.inflight.remove(&key);
                self.pending.remove(&key);
                self.attempts.remove(&kunci_gen);
                None
            }
        }
    }

    /// Pull succeeded. Returns the generation that arrived meanwhile (if any); the caller must run the chain once more for it.
    pub(crate) fn sukses_tarik(&mut self, topic: &str, from: &str, gen: &str) -> Option<String> {
        let key = (topic.to_string(), from.to_string());
        self.attempts
            .remove(&(topic.to_string(), from.to_string(), gen.to_string()));
        match self.pending.get(&key).map(|(g, _)| g.clone()) {
            Some(g) if g != gen => Some(g),
            _ => {
                self.inflight.remove(&key);
                self.pending.remove(&key);
                None
            }
        }
    }

    /// Release the pair unconditionally, for exits that are neither success nor budget exhaustion.
    /// A leaked `inflight` blocks the pair for the process lifetime; `sukses_tarik` here would keep `inflight` when `pending` holds another generation.
    pub(crate) fn lepaskan(&mut self, topic: &str, from: &str) {
        let key = (topic.to_string(), from.to_string());
        self.inflight.remove(&key);
        self.pending.remove(&key);
        self.attempts
            .retain(|(t, f, _), _| !(t == topic && f == from));
    }

    fn catat_tertunda(&mut self, key: (String, String), gen: &str, now_ms: i64) {
        match self.pending.get_mut(&key) {
            Some(slot) => slot.0 = gen.to_string(),
            None => {
                self.pending.insert(key, (gen.to_string(), now_ms));
            }
        }
    }

    fn mulai(&mut self, key: (String, String), gen: &str, now_ms: i64) {
        self.seen.insert(key.clone(), gen.to_string());
        self.pulled_at.insert(key.clone(), now_ms);
        self.inflight.insert(key);
    }

    /// Take one dial token. `Err(rest_ms)` = bucket empty, refilled in that long.
    fn ambil_token(&mut self, now_ms: i64) -> Result<(), u64> {
        // `last` is clamped forward so it never lags more than a full refill: otherwise after an hour idle every call would compute a full refill while `token_at` advances only 24s, letting a poke storm through hundreds of dials instead of 8.
        let last = *self.token_at.get_or_insert(now_ms);
        let paling_lama = i64::from(SENTINEL_DIAL_BURST) * SENTINEL_DIAL_REFILL_MS;
        let last = last.max(now_ms - paling_lama);
        let lewat = (now_ms - last).max(0);
        // Saturate at the bucket cap BEFORE `as u32`: a very long gap would make the quotient overflow and `as` truncate silently (the release profile has no `overflow-checks`).
        let naik = lewat
            .saturating_div(SENTINEL_DIAL_REFILL_MS)
            .min(i64::from(SENTINEL_DIAL_BURST)) as u32;
        if naik > 0 {
            self.tokens = (self.tokens + naik).min(SENTINEL_DIAL_BURST);
            self.token_at = Some(last + i64::from(naik) * SENTINEL_DIAL_REFILL_MS);
        }
        if self.tokens == 0 {
            let sejak = now_ms - self.token_at.unwrap_or(now_ms);
            return Err((SENTINEL_DIAL_REFILL_MS - sejak).clamp(1, SENTINEL_DIAL_REFILL_MS) as u64);
        }
        self.tokens -= 1;
        Ok(())
    }

    /// Writer-side brake, same principle: throttled means scheduled, not dropped; with no third write, the change would stop propagating.
    pub(crate) fn decide_emit(&mut self, topic: &str, gen: &str, now_ms: i64) -> EmitDecision {
        if let Some(last) = self.emitted_at.get(topic) {
            let lewat = now_ms - *last;
            if lewat < EMIT_MIN_GAP_MS {
                let sudah_terjadwal = self.emit_owed.contains_key(topic);
                self.emit_owed.insert(topic.to_string(), gen.to_string());
                self.prune();
                return if sudah_terjadwal {
                    EmitDecision::Lewati // the existing schedule broadcasts the newest generation
                } else {
                    EmitDecision::Nanti((EMIT_MIN_GAP_MS - lewat) as u64)
                };
            }
        }
        self.emitted_at.insert(topic.to_string(), now_ms);
        self.prune();
        EmitDecision::Sekarang
    }

    /// Called by a DEFERRED broadcast when its turn comes.
    pub(crate) fn ambil_utang_siar(&mut self, topic: &str, now_ms: i64) -> Option<String> {
        let gen = self.emit_owed.remove(topic)?;
        self.emitted_at.insert(topic.to_string(), now_ms);
        Some(gen)
    }

    /// Cancel the broadcast record when it never went out (topic missing or broadcast failed).
    pub(crate) fn batalkan_siaran(&mut self, topic: &str) {
        self.emitted_at.remove(topic);
    }

    /// Evict the oldest entries past the cap, so the map does not grow for the process lifetime.
    fn prune(&mut self) {
        // Evict the OLDEST, not `keys().next()`: retry-chain entries are tens of seconds old and would be the usual victims.
        while self.pending.len() > MAX_STATE_ENTRIES {
            let Some(k) = self
                .pending
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.pending.remove(&k);
        }
        while self.attempts.len() > MAX_STATE_ENTRIES {
            let Some(k) = self.attempts.keys().next().cloned() else {
                break;
            };
            self.attempts.remove(&k);
        }
        while self.inflight.len() > MAX_STATE_ENTRIES {
            let Some(k) = self.inflight.iter().next().cloned() else {
                break;
            };
            self.inflight.remove(&k);
        }
        while self.emit_owed.len() > MAX_STATE_ENTRIES {
            let Some(k) = self.emit_owed.keys().next().cloned() else {
                break;
            };
            self.emit_owed.remove(&k);
        }
        if self.pulled_at.len() > MAX_STATE_ENTRIES {
            if let Some(tertua) = self
                .pulled_at
                .iter()
                .min_by_key(|(_, t)| **t)
                .map(|(k, _)| k.clone())
            {
                self.pulled_at.remove(&tertua);
                self.seen.remove(&tertua);
            }
        }
        if self.emitted_at.len() > MAX_STATE_ENTRIES {
            if let Some(tertua) = self
                .emitted_at
                .iter()
                .min_by_key(|(_, t)| **t)
                .map(|(k, _)| k.clone())
            {
                self.emitted_at.remove(&tertua);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric::GOSSIP_PAYLOAD_LIMIT;

    fn topik() -> String {
        "a1".repeat(32)
    }
    fn penulis() -> String {
        "b2".repeat(32)
    }

    #[test]
    fn roundtrip_encode_parse() {
        let b = encode(SentinelMode::Doc, &topik(), &penulis(), "0123456789abcdef", 1000);
        let s = parse(&b, SentinelMode::Doc, &topik(), 1200).expect("must parse");
        assert_eq!(s.v, 1);
        assert_eq!(s.f, penulis());
        assert_eq!(s.g, "0123456789abcdef");
    }

    #[test]
    fn muat_jauh_di_bawah_batas_frame() {
        // Worst-case size: 64-hex topic + 64-hex endpoint + 16-hex generation.
        let b = encode(SentinelMode::Feed, &topik(), &penulis(), "0123456789abcdef", 1_786_000_000_000);
        assert!(b.len() <= SENTINEL_MAX, "sentinel {} byte", b.len());
        assert!(
            b.len() < GOSSIP_PAYLOAD_LIMIT / 4,
            "sentinel must be far below the frame limit, not borderline ({} bytes)",
            b.len()
        );
    }

    #[test]
    fn peer_lama_menjatuhkannya_dengan_bersih() {
        let b = encode(SentinelMode::Doc, &topik(), &penulis(), "abc", 1000);
        // Old MergeDoc path: not a valid automerge chunk.
        assert!(
            automerge::AutoCommit::load(&b).is_err(),
            "sentinel must not parse as an automerge snapshot"
        );
        // Old AppendFeed path: not JSON at all, so `from_slice` fails and returns.
        assert!(serde_json::from_slice::<serde_json::Value>(&b).is_err());
    }

    #[test]
    fn muatan_sah_tak_pernah_terbaca_sentinel() {
        // A REAL automerge snapshot.
        let mut doc = automerge::AutoCommit::new();
        {
            use automerge::transaction::Transactable;
            doc.put(automerge::ROOT, "k", "v").unwrap();
        }
        assert!(!is_sentinel(&doc.save()));
        // A REAL FeedEvent (JSON shape).
        assert!(!is_sentinel(br#"{"app":"dmarket","feed_id":"aa","event_id":"bb"}"#));
        // And random ephemeral payload.
        assert!(!is_sentinel(&[0u8, 1, 2, 3]));
    }

    #[test]
    fn penolakan_yang_tak_butuh_keadaan_node() {
        let t = topik();
        let ok = encode(SentinelMode::Doc, &t, &penulis(), "abc", 1000);
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000).is_some());

        // mode differs from the local reader
        assert!(parse(&ok, SentinelMode::Feed, &t, 1000).is_none());
        // topic differs from the local reader (stray or forged poke)
        assert!(parse(&ok, SentinelMode::Doc, &"c3".repeat(32), 1000).is_none());
        // stale and from the future
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000 + SENTINEL_TTL_MS + 1).is_none());
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000 - SENTINEL_TTL_MS - 1).is_none());
        // unknown version
        let mut v2 = ok.clone();
        let pos = v2.windows(5).position(|w| w == b"\"v\":1").expect("field v");
        v2[pos + 4] = b'9';
        assert!(parse(&v2, SentinelMode::Doc, &t, 1000).is_none());
        // `f` is not an endpoint_id
        let palsu = encode(SentinelMode::Doc, &t, "pendek", "abc", 1000);
        assert!(parse(&palsu, SentinelMode::Doc, &t, 1000).is_none());
        // too long
        let gemuk = encode(SentinelMode::Doc, &"d4".repeat(400), &penulis(), "abc", 1000);
        assert!(parse(&gemuk, SentinelMode::Doc, &"d4".repeat(400), 1000).is_none());
        // not a sentinel at all
        assert!(parse(b"{}", SentinelMode::Doc, &t, 1000).is_none());
    }

    #[test]
    fn dedupe_generasi_memangkas_salinan_kembar() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // Plumtree delivers the same copy via several neighbours: zero extra dials.
        for i in 1..8 {
            assert_eq!(
                st.decide_pull(&t, &f, "gen-1", i * 10),
                PullDecision::Lewati,
                "duplicate copies must not pull"
            );
        }
    }

    /// A debounced poke must be RESCHEDULED, not dropped; plumtree duplicates arrive within milliseconds.
    #[test]
    fn colekan_yang_kena_debounce_dijadwalkan_bukan_dibuang() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // The pull is DONE, so the debounce window matters only now; while running, `inflight` holds it back.
        assert_eq!(st.sukses_tarik(&t, &f, "gen-1"), None);

        // A DIFFERENT generation inside the debounce window is scheduled with the rest of the window.
        let d = st.decide_pull(&t, &f, "gen-2", 1000);
        assert_eq!(d, PullDecision::Nanti((PULL_DEBOUNCE_MS - 1000) as u64));

        // Further pokes while the schedule lives only update its generation: one schedule per pair.
        assert_eq!(st.decide_pull(&t, &f, "gen-3", 1100), PullDecision::Lewati);

        // When its turn comes, the NEWEST collected generation is pulled.
        assert_eq!(
            st.lanjutkan_tertunda(&t, &f, "gen-2", PULL_DEBOUNCE_MS),
            LanjutTarik::Mulai("gen-3".to_string())
        );
    }

    /// A FAILED pull is rescheduled with backoff and the last attempt is redirected to another peer.
    #[test]
    fn tarikan_gagal_dijadwalkan_ulang_sampai_peer_lain() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);

        let mut jeda = vec![];
        let mut percobaan = vec![];
        let mut now = 100;
        while let Some(r) = st.gagal_tarik(&t, &f, "gen-1", now) {
            jeda.push(r.jeda_ms);
            percobaan.push(r.percobaan);
            now += r.jeda_ms as i64 + 10;
            assert_eq!(r.gen, "gen-1");
        }
        assert_eq!(jeda, PULL_RETRY_BACKOFF_MS.to_vec(), "backoff rises stepwise");
        assert_eq!(
            percobaan,
            vec![1, 2, PERCOBAAN_PEER_LAIN],
            "last attempt redirected to another peer"
        );
        // Chain over: bookkeeping is clean, future pokes start from zero.
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert!(!st.pending.contains_key(&(t.clone(), f.clone())));
        assert_eq!(
            st.decide_pull(&t, &f, "gen-1", now + PULL_DEBOUNCE_MS),
            PullDecision::Sekarang
        );
    }

    /// A failure must not open the dial door before backoff runs: a new-generation poke must attach to the existing schedule, not start a concurrent dial.
    #[test]
    fn gagal_tarik_tak_membuka_dial_sebelum_backoff() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert!(st.gagal_tarik(&t, &f, "gen-1", 100).is_some());
        assert_eq!(
            st.decide_pull(&t, &f, "gen-2", 110),
            PullDecision::Lewati,
            "a new generation attaches to the existing schedule instead of dialing"
        );
        assert_eq!(
            st.decide_pull(&t, &f, "gen-3", 10_000),
            PullDecision::Lewati,
            "even past the debounce, a live chain keeps its exclusion"
        );
    }

    /// A newer generation must not be overwritten by an older one that just failed (`or_insert`), and the chain must SWITCH to it.
    #[test]
    fn gagal_tarik_beralih_ke_generasi_lebih_baru() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // A gen-2 poke arrives while the gen-1 dial runs.
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        let r = st.gagal_tarik(&t, &f, "gen-1", 100).expect("chain continues");
        assert_eq!(r.gen, "gen-2", "the newest generation is chased");
        assert_eq!(r.percobaan, 0, "a new generation gets its own attempt budget");
    }

    /// Worst invariant violation: an exhausted chain must not drop a NEWER `pending` (the last write before silence).
    #[test]
    fn rantai_berakhir_tak_membuang_pending_yang_lebih_baru() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        let mut now = 100;
        // Exhaust the gen-1 budget.
        for _ in 0..PULL_RETRY_BACKOFF_MS.len() {
            let r = st.gagal_tarik(&t, &f, "gen-1", now).expect("budget remains");
            now += r.jeda_ms as i64;
        }
        // A new poke arrives just before the last attempt fails.
        assert_eq!(st.decide_pull(&t, &f, "gen-9", now), PullDecision::Lewati);
        let r = st
            .gagal_tarik(&t, &f, "gen-1", now + 1)
            .expect("something newer exists: the chain MUST continue, not end");
        assert_eq!(r.gen, "gen-9");
    }

    /// Success must not swallow a poke that arrived during the pull; it may represent a write after the snapshot.
    #[test]
    fn sukses_mengembalikan_generasi_yang_menyusul() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        assert_eq!(
            st.sukses_tarik(&t, &f, "gen-1").as_deref(),
            Some("gen-2"),
            "the one that arrived meanwhile must run once more"
        );
        // The second round finished with nothing behind it: the chain may end clean.
        assert_eq!(st.sukses_tarik(&t, &f, "gen-2"), None);
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert!(!st.pending.contains_key(&(t, f)));
    }

    /// `inflight` is the mutual exclusion and must survive `prune` evicting `seen`/`pulled_at` mid-dial.
    #[test]
    fn inflight_mencegah_task_kedua_walau_penanda_hilang() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        st.seen.remove(&(t.clone(), f.clone()));
        st.pulled_at.remove(&(t.clone(), f.clone()));
        assert_eq!(
            st.decide_pull(&t, &f, "gen-2", 60_000),
            PullDecision::Lewati,
            "without inflight this would be Sekarang: two chains hammering the same door"
        );
    }

    /// Token bucket protects OUR dial slots; an empty bucket schedules, never drops.
    #[test]
    fn ember_token_menjadwalkan_bukan_membuang() {
        let mut st = SentinelState::default();
        let t = topik();
        // Exhaust the burst with distinct writers (each pair has its own debounce quota).
        for i in 0..SENTINEL_DIAL_BURST {
            assert_eq!(
                st.decide_pull(&t, &format!("{i:064x}"), "g", 0),
                PullDecision::Sekarang
            );
        }
        let habis = st.decide_pull(&t, &"ff".repeat(32), "g", 0);
        assert!(
            matches!(habis, PullDecision::Nanti(ms) if ms > 0),
            "an empty bucket must SCHEDULE, not Lewati: got {habis:?}"
        );
        // And the schedule is actually recorded, not just a returned number.
        assert!(st.pending.contains_key(&(t.clone(), "ff".repeat(32))));

        // After the refill time passes, the deferred pull may run.
        let lanjut = st.lanjutkan_tertunda(&t, &"ff".repeat(32), "g", SENTINEL_DIAL_REFILL_MS + 1);
        assert_eq!(lanjut, LanjutTarik::Mulai("g".to_string()));
    }

    /// A leaked `inflight` locks the `(topic, writer)` pair forever, so non-success exits must use `lepaskan`, unconditionally.
    #[test]
    fn lepaskan_membuka_kunci_walau_ada_generasi_menunggu() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        // The trap: `sukses_tarik` here HOLDS the lock.
        assert_eq!(st.sukses_tarik(&t, &f, "gen-1").as_deref(), Some("gen-2"));
        assert!(st.inflight.contains(&(t.clone(), f.clone())));

        st.lepaskan(&t, &f);
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert_eq!(
            st.decide_pull(&t, &f, "gen-3", 60_000),
            PullDecision::Sekarang,
            "after release this pair must be pullable again"
        );
    }

    /// The bucket must not overflow through a silently truncating `as u32` on a very long gap (release has no `overflow-checks`).
    #[test]
    fn ember_tak_jebol_saat_jeda_ekstrem() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_pull(&t, &penulis(), "g", 0), PullDecision::Sekarang);
        // A time jump whose quotient far exceeds u32::MAX.
        assert!(st.ambil_token(i64::MAX / 2).is_ok());
        assert!(
            st.tokens < SENTINEL_DIAL_BURST,
            "after taking one token the bucket must not stay full (={})",
            st.tokens
        );
        assert!(st.tokens <= SENTINEL_DIAL_BURST, "bucket must not exceed its cap");
    }

    /// After a long idle the bucket must not fully refill on EVERY call: `token_at` advances only `naik * REFILL` while the clock jumped an hour. A single-take test is blind to this.
    #[test]
    fn ember_tak_terisi_ulang_penuh_tiap_panggilan_sesudah_diam() {
        let mut st = SentinelState::default();
        // Drain the bucket, then idle for a long time.
        for _ in 0..SENTINEL_DIAL_BURST {
            st.ambil_token(0).expect("initial burst");
        }
        let sejam = 3_600_000i64;
        let mut lolos = 0;
        for _ in 0..200 {
            if st.ambil_token(sejam).is_ok() {
                lolos += 1;
            }
        }
        assert!(
            lolos <= SENTINEL_DIAL_BURST as usize,
            "after an hour idle, one instant may only let one burst through ({lolos} passed)"
        );
    }

    /// A `pending` entry evicted by `prune` must not stop the chain; the caller uses its own fallback generation.
    #[test]
    fn pending_terusir_tak_menghentikan_rantai() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 10), PullDecision::Lewati);
        st.pending.remove(&(t.clone(), f.clone())); // as if evicted by prune
        assert_eq!(
            st.lanjutkan_tertunda(&t, &f, "gen-2", 20),
            LanjutTarik::Mulai("gen-2".to_string()),
            "a missing schedule is no reason to stop"
        );
    }

    /// `prune` evicts the OLDEST schedule, not an arbitrary key.
    #[test]
    fn prune_mengusir_jadwal_tertua() {
        let mut st = SentinelState::default();
        let t = topik();
        for i in 0..(MAX_STATE_ENTRIES + 20) {
            st.pending
                .insert((t.clone(), format!("{i:064x}")), ("g".into(), i as i64));
        }
        let tertua = (t.clone(), format!("{:064x}", 0));
        let termuda = (t.clone(), format!("{:064x}", MAX_STATE_ENTRIES + 19));
        st.prune();
        assert!(st.pending.len() <= MAX_STATE_ENTRIES);
        assert!(!st.pending.contains_key(&tertua), "the oldest must go");
        assert!(st.pending.contains_key(&termuda), "the youngest must stay");
    }

    #[test]
    fn penulis_berbeda_tak_saling_menahan() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_pull(&t, &penulis(), "g", 0), PullDecision::Sekarang);
        assert_eq!(
            st.decide_pull(&t, &"e5".repeat(32), "g", 1),
            PullDecision::Sekarang,
            "another writer has its own quota"
        );
    }

    #[test]
    fn rem_sisi_penulis_menahan_burst_tanpa_menelan_yang_terakhir() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_emit(&t, "g1", 0), EmitDecision::Sekarang);
        // Second write inside the brake window: SCHEDULED, not lost.
        assert_eq!(
            st.decide_emit(&t, "g2", 200),
            EmitDecision::Nanti((EMIT_MIN_GAP_MS - 200) as u64)
        );
        // Third write while the schedule lives only updates its generation.
        assert_eq!(st.decide_emit(&t, "g3", 300), EmitDecision::Lewati);
        assert_eq!(
            st.ambil_utang_siar(&t, EMIT_MIN_GAP_MS).as_deref(),
            Some("g3"),
            "the LATEST generation is broadcast, not the oldest"
        );
        assert!(st.ambil_utang_siar(&t, EMIT_MIN_GAP_MS).is_none());
        assert_eq!(
            st.decide_emit(&"f6".repeat(32), "g", 0),
            EmitDecision::Sekarang,
            "another topic is not braked"
        );
    }

    /// A broadcast that never happened (topic not subscribed / broadcast failed) must not consume the 1s brake window.
    #[test]
    fn siaran_yang_batal_tak_memakan_jendela() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_emit(&t, "g1", 0), EmitDecision::Sekarang);
        st.batalkan_siaran(&t);
        assert_eq!(st.decide_emit(&t, "g2", 10), EmitDecision::Sekarang);
    }

    #[test]
    fn pembukuan_tak_tumbuh_selamanya() {
        let mut st = SentinelState::default();
        for i in 0..(MAX_STATE_ENTRIES + 50) {
            st.decide_pull(&topik(), &format!("{i:064x}"), "g", i as i64);
            st.decide_emit(&format!("{i:064x}"), "g", i as i64);
            // Also grow the deferred path: one writer with back-to-back pokes.
            st.decide_pull(&topik(), &format!("{i:064x}"), "g2", i as i64);
        }
        assert!(st.pulled_at.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.seen.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.emitted_at.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.pending.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.emit_owed.len() <= MAX_STATE_ENTRIES + 1);
    }
}
