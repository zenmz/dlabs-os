//! Bukti hidup per-kontak ("liveness") — preferensi/pengamatan LOKAL node ini saja,
//! TIDAK di-CRDT-sync ke peer manapun (pola persis `pins.rs`/`trust.rs`/`local_names.rs`).
//!
//! Kenapa BUKAN CRDT: "aku terakhir berhasil menjangkau X pada t" adalah pengamatan
//! SEPIHAK node ini terhadap jaringan yang dilihatnya. Kalau disebar lewat merge:
//! (1) ghost bisa DIBANGKITKAN lagi — satu peer yang punya `last_ok` lama tinggal
//! merge dan mayat hidup kembali di seluruh mesh; (2) klaim "mati" jadi SPOOFABLE —
//! peer jahat bisa menaikkan `fail_streak` orang lain untuk menyembunyikannya dari
//! direktori tetangga. Sama persis alasan `trusted` dipindah keluar dari ContactStore.
//!
//! Store ini menjawab cacat `directory-no-liveness-pruning-dead-peers-linger`: filter
//! lama memakai `updated_at` (waktu perubahan KONTEN nickname/enc_pubkey) sebagai proksi
//! last-seen — proksi yang salah, karena ghost dari sesi minggu ini selalu "segar".
//!
//! DOKTRIN PENTING — sembunyikan karena TERBUKTI MATI, bukan karena TAK ADA BUKTI HIDUP.
//! Kalau syaratnya sekadar "tak ada bukti hidup", maka tiap kegagalan infrastruktur KITA
//! sendiri (daemon baru restart, sweep probe belum sampai giliran, jaringan putus sebentar)
//! akan menyembunyikan kontak HIDUP secara massal — bug yang lebih buruk dari ghost. Karena
//! itu `fail_streak` (bukti mati positif) adalah konjungsi wajib di `is_stale`: kontak yang
//! belum sempat diprobe punya `fail_streak == 0` → tak pernah disembunyikan. Sistem
//! terdegradasi ke perilaku lama (tampilkan semua) saat direktori terlalu besar untuk
//! dibuktikan — itu arah gagal yang benar.
//!
//! Lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §Liveness.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::state::Node;
use crate::util::{atomic_write, now_ms};

/// Ambang default TTL bukti hidup — 24 jam.
const DEFAULT_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// Masa tenggang default sejak kontak PERTAMA terlihat, sebelum ia boleh dinilai — 6 jam.
const DEFAULT_GRACE_MS: i64 = 6 * 60 * 60 * 1000;
/// Berapa kali berturut-turut harus gagal dijangkau sebelum dianggap mati.
const DEFAULT_FAIL_STREAK: u32 = 3;
/// `mark_alive` dari jalur panas (presence/gossip) di-koalesir — tulis paling sering 30 detik
/// sekali per peer, supaya hook di jalur panas tak berubah jadi badai lock + tulis disk.
const COALESCE_MS: i64 = 30_000;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct LivenessEntry {
    /// Kapan endpoint_id ini PERTAMA kali kita lihat di direktori (bukan kapan ia dibuat).
    #[serde(default)]
    pub(crate) first_seen_ms: i64,
    /// Kapan TERAKHIR kita punya bukti peer ini hidup (0 = belum pernah).
    #[serde(default)]
    pub(crate) last_ok_ms: i64,
    /// Kapan TERAKHIR kita mencoba membuktikannya (sukses maupun gagal). Kunci urut sweep
    /// round-robin — dipisah dari `last_ok_ms` supaya urutannya tak bias ke yang sehat.
    #[serde(default)]
    pub(crate) last_probe_ms: i64,
    /// Kegagalan menjangkau BERTURUT-TURUT. Direset nol oleh bukti hidup apa pun.
    #[serde(default)]
    pub(crate) fail_streak: u32,
}

#[derive(Serialize, Deserialize, Default)]
struct LivenessFile {
    #[serde(default)]
    peers: BTreeMap<String, LivenessEntry>,
}

/// Kebijakan penyembunyian — dibaca SEKALI dari env saat boot, `Copy`, tanpa Mutex.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LivenessPolicy {
    pub(crate) ttl_ms: i64,
    pub(crate) grace_ms: i64,
    pub(crate) fail_streak_min: u32,
    /// Kill switch. `false` = tetap kumpulkan bukti, tapi jangan sembunyikan apa pun.
    pub(crate) hide_enabled: bool,
}

impl Default for LivenessPolicy {
    fn default() -> Self {
        Self {
            ttl_ms: DEFAULT_TTL_MS,
            grace_ms: DEFAULT_GRACE_MS,
            fail_streak_min: DEFAULT_FAIL_STREAK,
            hide_enabled: true,
        }
    }
}

impl LivenessPolicy {
    /// Ambang dibaca dari ENV, BUKAN `config.json`. Alasannya keras: `writeDaemonConfig()`
    /// di Laravel (app/Services/P2pService.php) menulis ULANG `config.json` dengan tepat
    /// empat kunci, jadi field apa pun yang ditambahkan ke `Settings` akan terhapus diam-diam
    /// tiap boot `p2p:listen`. Jalur env sudah terbukti (supervisord menginterpolasi env
    /// container ke command line p2pd) dan tak menyentuh Laravel sama sekali.
    pub(crate) fn from_env() -> Self {
        fn env_i64(key: &str, default: i64) -> i64 {
            std::env::var(key)
                .ok()
                .and_then(|v| v.trim().parse::<i64>().ok())
                .filter(|v| *v >= 0)
                .unwrap_or(default)
        }
        let d = Self::default();
        Self {
            ttl_ms: env_i64("P2P_LIVENESS_TTL_MS", d.ttl_ms),
            grace_ms: env_i64("P2P_LIVENESS_GRACE_MS", d.grace_ms),
            fail_streak_min: env_i64("P2P_LIVENESS_FAIL_STREAK", d.fail_streak_min as i64).max(1)
                as u32,
            hide_enabled: !matches!(
                std::env::var("P2P_LIVENESS_HIDE").as_deref().map(str::trim),
                Ok("0") | Ok("false") | Ok("no")
            ),
        }
    }
}

/// Predikat inti — FUNGSI MURNI supaya bisa diuji tanpa jaringan/waktu nyata.
/// Entri absen (`None`) = belum pernah disemai → dianggap masih dalam masa tenggang → TAMPIL.
pub(crate) fn is_stale(entry: Option<&LivenessEntry>, now: i64, policy: LivenessPolicy) -> bool {
    let Some(e) = entry else { return false };
    let sudah_lewat_grace =
        e.first_seen_ms > 0 && now.saturating_sub(e.first_seen_ms) > policy.grace_ms;
    let bukti_hidup_segar =
        e.last_ok_ms > 0 && now.saturating_sub(e.last_ok_ms) <= policy.ttl_ms;
    let terbukti_mati = e.fail_streak >= policy.fail_streak_min;
    sudah_lewat_grace && !bukti_hidup_segar && terbukti_mati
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

    /// Catat bukti hidup. Di-koalesir `COALESCE_MS` supaya aman dipanggil dari jalur panas.
    /// Mengembalikan `true` kalau state benar-benar berubah.
    pub(crate) fn mark_alive(&mut self, id: &str, now: i64) -> bool {
        let e = self.data.peers.entry(id.to_string()).or_default();
        if e.first_seen_ms == 0 {
            e.first_seen_ms = now;
        }
        // `last_ok_ms > 0` wajib: entri baru (last_ok 0) tak boleh dianggap "baru saja
        // dicatat" — tanpa syarat ini, bukti hidup PERTAMA sebuah peer bisa terbuang.
        if e.last_ok_ms > 0 && e.fail_streak == 0 && now.saturating_sub(e.last_ok_ms) < COALESCE_MS
        {
            return false; // baru saja dicatat & tak ada kegagalan yang perlu dihapus
        }
        e.last_ok_ms = now;
        e.last_probe_ms = now;
        e.fail_streak = 0;
        self.dirty = true;
        true
    }

    /// Catat kegagalan menjangkau. `last_ok_ms` TIDAK disentuh — bukti hidup lama tetap
    /// jadi alasan sah untuk tampil selama masih dalam TTL.
    pub(crate) fn mark_fail(&mut self, id: &str, now: i64) {
        let e = self.data.peers.entry(id.to_string()).or_default();
        if e.first_seen_ms == 0 {
            e.first_seen_ms = now;
        }
        e.last_probe_ms = now;
        e.fail_streak = e.fail_streak.saturating_add(1);
        self.dirty = true;
    }

    /// Semai `first_seen_ms` untuk kontak yang belum punya entri. HANYA dipanggil dari tick
    /// maintenance — JANGAN dari handler GET: kalau seed tak dipersist, masa tenggang tak
    /// pernah kedaluwarsa dan seluruh fix jadi no-op senyap; kalau dipersist, GET jadi
    /// menulis disk.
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

    /// Buang entri kontak yang sudah tak ada di direktori — jaga file tetap bounded.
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

    /// Sasaran probe berikutnya: paling lama tak disentuh duluan (round-robin deterministik).
    /// SENGAJA bukan sampel acak — sampel acak `ANTIENTROPY_SAMPLE_SIZE` per tick butuh
    /// ≈ `N·ln N / SAMPLE` tick untuk mencakup semua kontak (N=5000 → ~7,4 hari, lebih lama
    /// dari TTL), jadi kontak hidup bisa kehabisan TTL semata-mata karena tak pernah kebagian
    /// giliran. Sapuan urut menurunkan cakupan penuh jadi `N/batch` tick.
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

    /// Tulis ke disk kalau ada perubahan. `to_vec` (bukan `to_vec_pretty`) — file ini bisa
    /// sebesar direktori kontak.
    pub(crate) fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        atomic_write(&self.path, &serde_json::to_vec(&self.data)?).context("tulis liveness.json")?;
        self.dirty = false;
        Ok(())
    }
}

// --- Helper lintas-modul -----------------------------------------------------
// ATURAN LOCK: `liveness` adalah LEAF. Ambil paling akhir, dan JANGAN memegang lock lain
// selagi memegangnya. Konkretnya: `mark_alive` harus dipanggil DI LUAR guard `contacts`
// (di `sync_bounded`, bukan di dalam `sync_contacts_with_peer`) dan di luar guard
// `online_peers` (hook `presence_up`). Ini `tokio::sync::Mutex` → salah urutan berarti
// hang senyap, bukan panic.

/// Catat bukti hidup untuk `id`. Ambil lock → tandai → lepas. Persist ditunda ke `flush()`
/// di tick maintenance (jalur panas tak boleh menulis disk).
pub(crate) async fn mark_alive(node: &Node, id: &str) {
    if id.is_empty() || id == node.self_id {
        return;
    }
    node.liveness.lock().await.mark_alive(id, now_ms());
}

/// Catat kegagalan menjangkau `id`.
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
        }
    }

    #[test]
    fn entri_absen_selalu_tampil() {
        assert!(!is_stale(None, 999_999, policy()));
    }

    #[test]
    fn dalam_masa_tenggang_tak_pernah_stale() {
        let e = LivenessEntry {
            first_seen_ms: 1_000,
            last_ok_ms: 0,
            last_probe_ms: 1_500,
            fail_streak: 9,
        };
        // now - first_seen = 500 <= grace 1000 → masih ditenggang walau jelas tak menjawab.
        assert!(!is_stale(Some(&e), 1_500, policy()));
    }

    #[test]
    fn bukti_hidup_segar_mengalahkan_fail_streak() {
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 10_000,
            last_probe_ms: 10_500,
            fail_streak: 9,
        };
        assert!(!is_stale(Some(&e), 10_500, policy()));
    }

    #[test]
    fn tanpa_bukti_mati_positif_tetap_tampil() {
        // Lewat grace, tak ada bukti hidup — TAPI belum pernah gagal (belum kebagian probe).
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 0,
            last_probe_ms: 0,
            fail_streak: 0,
        };
        assert!(!is_stale(Some(&e), 100_000, policy()));
        // fail_streak masih di bawah ambang.
        let e = LivenessEntry { fail_streak: 1, ..e };
        assert!(!is_stale(Some(&e), 100_000, policy()));
    }

    #[test]
    fn semua_syarat_terpenuhi_baru_stale() {
        let e = LivenessEntry {
            first_seen_ms: 1,
            last_ok_ms: 1_000,
            last_probe_ms: 90_000,
            fail_streak: 2,
        };
        assert!(is_stale(Some(&e), 100_000, policy()));
    }

    #[test]
    fn mark_alive_mereset_fail_streak() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_fail("a", 1_000);
        s.mark_fail("a", 2_000);
        assert_eq!(s.snapshot()["a"].fail_streak, 2);
        assert!(s.mark_alive("a", 3_000));
        let e = s.snapshot()["a"];
        assert_eq!(e.fail_streak, 0);
        assert_eq!(e.last_ok_ms, 3_000);
        assert_eq!(e.first_seen_ms, 1_000, "first_seen tak boleh bergeser");
    }

    #[test]
    fn mark_alive_dikoalesir_saat_sehat() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        assert!(s.mark_alive("a", 100_000));
        assert!(!s.mark_alive("a", 100_001), "koalesir dalam COALESCE_MS");
        assert!(s.mark_alive("a", 100_000 + COALESCE_MS));
    }

    #[test]
    fn seed_known_idempoten_dan_tak_menimpa() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_alive("a", 1_000);
        s.seed_known(&["a".into(), "b".into()], 5_000);
        s.seed_known(&["a".into(), "b".into()], 9_000);
        assert_eq!(s.snapshot()["a"].first_seen_ms, 1_000);
        assert_eq!(s.snapshot()["b"].first_seen_ms, 5_000);
        assert_eq!(s.snapshot().len(), 2);
    }

    #[test]
    fn retain_known_memangkas() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.seed_known(&["a".into(), "b".into(), "c".into()], 1_000);
        s.retain_known(&BTreeSet::from(["a".to_string(), "c".to_string()]));
        let snap = s.snapshot();
        assert!(snap.contains_key("a") && snap.contains_key("c") && !snap.contains_key("b"));
    }

    #[test]
    fn probe_targets_paling_lama_tak_disentuh_duluan() {
        let mut s = LivenessStore::load_or_create(Path::new("/nonexistent/liveness.json"));
        s.mark_alive("baru", 9_000);
        s.mark_alive("lama", 1_000);
        // "belum-pernah" tak punya entri → last_probe 0 → paling depan.
        let t = s.probe_targets(
            &["baru".into(), "lama".into(), "belum-pernah".into()],
            2,
        );
        assert_eq!(t, vec!["belum-pernah".to_string(), "lama".to_string()]);
    }

    #[test]
    fn policy_env_default_konservatif() {
        let p = LivenessPolicy::default();
        assert_eq!(p.ttl_ms, 24 * 60 * 60 * 1000);
        assert!(p.hide_enabled);
    }
}
