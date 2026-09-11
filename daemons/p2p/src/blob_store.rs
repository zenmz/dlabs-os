//! Pembukuan & housekeeping direktori blob masuk (`{runtime_dir}/incoming`).
//!
//! Sebelum modul ini direktori itu tumbuh SELAMANYA: nol TTL, nol kuota, nol GC — satu-satunya
//! penghapusan yang pernah menyentuhnya cuma sapuan `*.tmp`. Yang membuatnya tak bisa
//! diselesaikan dengan "pasang TTL" adalah kenyataan bahwa hampir semua isinya masih dirujuk:
//! tiap `file.id` di doc CRDT DChat (seumur riwayat), `artifactHash` rilis yang kita iklankan
//! sbg mirror, `proof_blob_id` order, dan sumber entri custody lokal.
//!
//! Dan kernel TIDAK BISA memindai doc untuk menemukan referensi itu: value doc DChat
//! terenkripsi dan `topic_keys` tak dipersist (`boot.rs`), jadi sesudah restart kernel melihat
//! NOL referensi. Mark-and-sweep atas doc CRDT karena itu mustahil, bukan cuma mahal.
//!
//! Penggantinya tiga lapis kekebalan:
//!   1. **asal-lokal** — byte yang kita unggah sendiri (`POST /blobs`) tak pernah kena LRU/TTL:
//!      kita satu-satunya sumber pull bagi penerima yang belum menarik. Setara `entry.local`
//!      custody, dan seperti di sana ia butuh plafonnya SENDIRI (`MAX_LOCAL_INCOMING_BYTES`)
//!      supaya tak bikin evict churn.
//!   2. **pin** — lapisan aplikasi menyematkan id yang ia andalkan (`blob_pins.json`). Sengaja
//!      domain-netral: kernel cuma tahu "id ini tak boleh disapu", tak tahu artifact/order/chat.
//!   3. **masa tenggang** — byte yang baru mendarat belum boleh disapu, karena ada jendela
//!      antara byte mendarat dan doc CRDT/DB merujuknya.
//!
//! Pembukuannya SIDECAR JSON per blob (`{id}.meta`), bukan satu file index: direktori ini punya
//! lima penulis, salah satunya PROSES LAIN (PHP `ArtifactStore::materializeToBlobStore()`).
//! Index tunggal = lost-update lintas proses, dan satu file korup = seluruh pembukuan hilang
//! sekaligus. Bukan mtime/atime juga: atime praktis mati (`relatime`/overlayfs), `link()` di
//! sisi PHP membuat mtime blob artifact = mtime zip sumbernya, dan timestamp tak bisa menyimpan
//! ASAL sama sekali.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::blob::is_valid_blob_id;
use crate::custody::InflightSet;

/// Plafon disk direktori blob masuk. 4× plafon custody (2 GiB) dan itu DISENGAJA: custody
/// menampung byte milik ORANG LAIN (murni beban), `incoming/` menampung data KITA yang
/// penghapusannya terlihat pemakai. 8 GiB = 128 blob di ukuran maksimum (`MAX_BLOB` 64 MiB)
/// atau ribuan lampiran chat. Env-nya sepadan `P2P_CUSTODY_MAX_BYTES`; SENGAJA bukan
/// `config.json` — `P2pService::writeDaemonConfig()` menulis ulang config dgn kunci tetap,
/// field asing terhapus senyap tiap boot.
pub(crate) const DEFAULT_MAX_INCOMING_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Plafon khusus blob ASAL-LOKAL, 25% dari plafon total — rasio yang sama persis dgn
/// `MAX_LOCAL_CUSTODY_BYTES` (512 MiB / 2 GiB). Ini bukan hiasan: tanpa plafon terpisah untuk
/// yang kebal-LRU, direktori yang mayoritas asal-lokal membuat sweeper CHURN — membuang blob
/// orang tiap tick karena total tak pernah bisa turun di bawah cap. Pelajaran itu sudah dibayar
/// sekali di custody.
pub(crate) const MAX_LOCAL_INCOMING_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// TTL default. Jauh lebih longgar dari mailbox/custody (7 hari) karena KELASNYA beda: di sana
/// byte sedang TRANSIT, di sini byte sedang DIMILIKI. Penghapusan di sini permanen —
/// `retryBlob` (dchat `lib/blobs.js`) hanya memulihkan selama pengirim masih punya salinannya.
/// 180 hari ≈ dua kuartal: melewati semua scroll-back chat yang realistis, tetap jadi batas atas
/// yang terbukti. `0` = TTL mati (hanya kuota yang menegakkan).
pub(crate) const DEFAULT_BLOB_TTL_SECS: u64 = 180 * 24 * 3600;
/// Jendela antara byte mendarat dan doc CRDT/DB merujuknya. Nyatanya hitungan detik, tapi 24 jam
/// praktis gratis (blob semuda itu tak pernah jadi kandidat LRU). Bisa di-override HANYA demi
/// uji e2e — harness tak bisa menunggu 24 jam (alasan sama `P2P_LIVENESS_TTL_MS`).
///
/// Ia juga yang menutup jendela sempit di `send_blob`: jalur itu menulis blob → `.mime` →
/// `stamp()` TANPA memegang `blob_inflight` (beda dari pull & custody), jadi sweep yang kebetulan
/// jatuh di antaranya melihat blob tanpa meta. Dengan tenggang default 24 jam itu mustahil;
/// menyetel tenggang ke 0 di luar harness membuka kembali celah itu.
pub(crate) const DEFAULT_BLOB_GRACE_MS: i64 = 24 * 3600 * 1000;
/// Jendela aman blob WARISAN (sudah di disk sebelum fitur ini, tanpa `.meta` sama sekali).
/// 14 hari memberi `p2p:blob-pins:sync` — yang jalan tiap boot `p2p:listen` — banyak kesempatan
/// menyematkan artifact & bukti bayar lama sebelum satu pun jadi kandidat sapu.
pub(crate) const DEFAULT_BLOB_ADOPT_GRACE_MS: i64 = 14 * 24 * 3600 * 1000;
/// Batas entri peta akses in-memory. Tanpa plafon ia tumbuh seumur proses (pelajaran
/// `MAX_BACKOFF_ENTRIES` di custody.rs).
pub(crate) const MAX_ATIME_ENTRIES: usize = 4096;

pub(crate) fn max_incoming_total_bytes() -> u64 {
    env_u64("P2P_BLOB_MAX_BYTES")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_INCOMING_TOTAL_BYTES)
}

/// `0` VALID di sini (= TTL mati), jadi tak boleh disaring `> 0` seperti plafon byte.
pub(crate) fn blob_ttl_secs() -> u64 {
    env_u64("P2P_BLOB_TTL_SECS").unwrap_or(DEFAULT_BLOB_TTL_SECS)
}

/// `0` VALID (= tanpa tenggang), dipakai harness untuk mengisolasi jalur kuota+LRU.
pub(crate) fn blob_grace_ms() -> i64 {
    env_u64("P2P_BLOB_GRACE_MS").map_or(DEFAULT_BLOB_GRACE_MS, |v| v as i64)
}

pub(crate) fn blob_adopt_grace_ms() -> i64 {
    env_u64("P2P_BLOB_ADOPT_GRACE_MS").map_or(DEFAULT_BLOB_ADOPT_GRACE_MS, |v| v as i64)
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse::<u64>().ok()
}

// --- metadata ---------------------------------------------------------------

/// Asal byte. Hanya boleh NAIK ke `Local`, tak pernah turun: mengirim ulang byte yang dulu
/// kita terima dari orang membuat kita benar-benar jadi sumbernya, sementara menerima kembali
/// byte yang asalnya dari kita sendiri tak boleh mencabut kekebalannya.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BlobOrigin {
    /// Kita yang mengunggahnya (`POST /blobs`) — kita sumber pull bagi penerima.
    Local,
    /// Mendarat dari peer (BLOB_ALPN / pull / custody).
    Remote,
    /// Warisan: sudah di disk sebelum pembukuan ini ada. Diperlakukan `Remote`, tapi dilindungi
    /// `adopt_grace` sejak distempel.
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
    /// Diisi HANYA saat blob warisan diadopsi — penanda "umurnya cuma tebakan dari mtime".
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

    /// Kunci LRU: sentuhan terakhir, dengan lantai waktu mendarat. Sentuhan yang hilang karena
    /// crash cuma membuat blob tampak lebih tua — digenapi masa tenggang, dan eviction toh
    /// hanya jalan saat melewati kuota.
    pub(crate) fn lru_key(&self) -> i64 {
        self.last_access.max(self.received_at)
    }
}

/// mtime dalam ms, dgn `now` sebagai fallback. `unwrap_or(0)` seperti `custody::file_age_ms`
/// TIDAK boleh dipakai di sini: mtime tak terbaca akan berarti "lahir 1970" → umur 56 tahun →
/// TTL menghapusnya seketika di tick pertama. Ada test regresinya.
fn mtime_ms(meta: &std::fs::Metadata, now: i64) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .filter(|ms| *ms > 0)
        .unwrap_or(now)
}

// --- store ------------------------------------------------------------------

pub(crate) struct BlobStore {
    dir: PathBuf,
}

impl BlobStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("buat dir blob {dir:?}"))?;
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

    /// Nama tmp EKSPLISIT, bukan `util::atomic_write`: helper itu memaksa ekstensi `.tmp` lewat
    /// `with_extension`, jadi `{id}.meta` akan ditulis sbg `{id}.tmp` — bertabrakan dgn tmp
    /// transfer dan menimpanya. Jebakan yang sama sudah didokumentasikan di
    /// `CustodyStore::part_path`. Ekstensi akhirnya tetap `tmp` supaya sisa yang gagal ikut
    /// tersapu `sweep_stale_tmp`.
    fn write_meta(&self, id: &str, meta: &BlobMeta) -> Result<()> {
        let path = self.meta_path(id).context("blob id tak valid")?;
        let tmp = self.dir.join(format!("{id}.meta.tmp"));
        std::fs::write(&tmp, serde_json::to_vec(meta)?).context("tulis meta blob")?;
        std::fs::rename(&tmp, &path).context("rename meta blob")?;
        Ok(())
    }

    pub(crate) fn get(&self, id: &str) -> Option<BlobMeta> {
        let path = self.meta_path(id)?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// Stempel sesudah byte mendarat di tempat FINAL — urutannya penting (meta ditulis setelah
    /// rename, pola `CustodyStore::commit`) supaya entri setengah jadi tak pernah terlihat.
    /// Idempoten: dipanggil ulang atas blob yang sudah ada cuma menyegarkan sentuhan, dan
    /// menaikkan `origin` ke `Local` kalau memang layak naik.
    pub(crate) fn stamp(&self, id: &str, origin: BlobOrigin, now: i64) {
        let Some(blob) = self.blob_path(id) else { return };
        let size = std::fs::metadata(&blob).map(|m| m.len()).unwrap_or(0);
        let meta = match self.get(id) {
            Some(mut prev) => {
                if origin == BlobOrigin::Local {
                    prev.origin = BlobOrigin::Local; // ratchet: naik boleh, turun tidak.
                }
                prev.last_access = now;
                prev.size = size;
                prev
            }
            None => BlobMeta::fresh(origin, now, size),
        };
        if let Err(e) = self.write_meta(id, &meta) {
            tracing::warn!(id, error = %e, "gagal tulis meta blob");
        }
    }

    /// Lipat sentuhan yang terkumpul di memori ke sidecar. Dipanggil dari tick (di dalam
    /// `spawn_blocking`) — BUKAN dari jalur render: `GET /blobs/{id}` dipanggil tiap kali
    /// browser menggambar satu foto, dan menulis disk di sana berarti satu tulis per render.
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

    /// SATU `read_dir` untuk seluruh direktori. Blob tanpa `.meta` (warisan) disintesis di
    /// memori dari mtime — MURNI BACA, tak menulis apa pun; yang mempersistensinya
    /// `adopt_legacy`. Pemisahan itu disengaja supaya `GET /blobs/status` tak menulis disk.
    pub(crate) fn all(&self, now: i64) -> Vec<(String, BlobMeta)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            // Blob final = nama PERSIS sha256 hex, tanpa ekstensi apa pun. Ini sekaligus
            // menyaring `.mime`, `.meta`, dan semua ragam `.tmp`.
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
                    adopted_at: None, // belum diadopsi — `adopt_legacy` yang menstempel.
                }
            });
            out.push((name.to_string(), meta));
        }
        out
    }

    /// Persistensikan sidecar untuk blob warisan. `adopted_at = now` adalah penanda "umur blob
    /// ini cuma tebakan dari mtime", dan itulah yang membuat sweeper menahannya selama
    /// `adopt_grace` — tanpa penanda ini artifact & bukti bayar yang sudah di disk sebelum
    /// fitur ini bisa hilang di tick pertama sesudah upgrade.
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

    /// Termasuk sidecar & `.tmp` yang sedang ditulis — kuota harus jujur, kalau tidak transfer
    /// bersamaan bisa melewati plafon (alasan sama `CustodyStore::total_disk_bytes`).
    pub(crate) fn total_disk_bytes(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .fold(0u64, |acc, m| acc.saturating_add(m.len()))
    }

    /// `(count, bytes, local_bytes)` — satu scan dipakai bertiga.
    pub(crate) fn status(&self, now: i64) -> (usize, u64, u64) {
        let items = self.all(now);
        let local = items
            .iter()
            .filter(|(_, m)| m.origin == BlobOrigin::Local)
            .fold(0u64, |acc, (_, m)| acc.saturating_add(m.size));
        (items.len(), self.total_disk_bytes(), local)
    }
}

// --- peta akses in-memory ---------------------------------------------------

/// `blob_id → ms akses terakhir`. Dibaca/ditulis di jalur panas (`GET /blobs/{id}`), jadi
/// `std::sync::Mutex` — dipegang O(1) dan TAK PERNAH melintasi `await` (pola `blob_inflight`).
pub(crate) type AtimeMap = std::sync::Arc<std::sync::Mutex<HashMap<String, i64>>>;

fn lock_atime(map: &AtimeMap) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
    // Mutex teracuni tak boleh mematikan pembukuan secara senyap (alasan sama `custody::lock_set`).
    map.lock().unwrap_or_else(|e| e.into_inner())
}

/// Catat satu akses. Nol I/O — tick sweeper yang melipatnya ke disk.
pub(crate) fn note_access(map: &AtimeMap, id: &str, now: i64) {
    let mut guard = lock_atime(map);
    if guard.len() >= MAX_ATIME_ENTRIES && !guard.contains_key(id) {
        // Buang sentuhan tertua, bukan menolak yang baru: yang baru justru bukti liveness
        // paling segar. Hanya jalan di plafon, dan peta ini dikuras tiap tick.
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

// --- kelayakan sapu ---------------------------------------------------------

/// Keputusan "boleh disapu?" — fungsi MURNI supaya keempat kekebalan bisa diuji tanpa disk,
/// jaringan, atau waktu nyata.
///
/// `pinned`/`inflight` diperiksa oleh pemanggil terhadap himpunan HIDUP tepat sebelum tiap
/// penghapusan, bukan potret awal tick (alasan lengkap di `CustodyStore::sweep_expired`).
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
        return false; // kita satu-satunya sumber pull; punya plafonnya sendiri.
    }
    if let Some(adopted) = meta.adopted_at {
        if now < adopted.saturating_add(adopt_grace_ms) {
            return false; // warisan: umurnya cuma tebakan mtime, jangan buru-buru.
        }
    }
    now >= meta.lru_key().saturating_add(grace_ms)
}

/// Sudah lewat TTL? `ttl_secs == 0` mematikan TTL sepenuhnya.
pub(crate) fn is_expired(meta: &BlobMeta, now: i64, ttl_secs: u64) -> bool {
    if ttl_secs == 0 {
        return false;
    }
    let ttl_ms = (ttl_secs as i64).saturating_mul(1000);
    now >= meta.lru_key().saturating_add(ttl_ms)
}

/// Sapu `*.tmp` yatim (task mati di tengah transfer) yang lebih tua dari `max_age_ms`. Pindahan
/// dari `custody.rs`: direktori ini sekarang punya satu pemilik housekeeping.
pub(crate) fn sweep_stale_tmp(dir: &Path, now: i64, max_age_ms: i64) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("tmp") {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        // Di sini `unwrap_or(0)` justru AMAN — mtime tak terbaca berarti tmp itu disapu, dan
        // membuang tmp yatim tak pernah menghilangkan data. Kebalikan dari `mtime_ms`.
        if crate::custody::file_age_ms(&meta, now) > max_age_ms {
            let _ = std::fs::remove_file(&path);
            n += 1;
        }
    }
    n
}

/// Sidecar tanpa blob-nya. Yatim seperti ini SUDAH bisa lahir hari ini: `send_blob` menulis
/// `.mime` tanpa memeriksa tulis blob-nya berhasil.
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

/// Buang yang melewati TTL. Mengembalikan jumlah yang benar-benar dihapus.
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

/// LRU tertua-dulu sampai total di bawah `cap`. Blob kebal (lokal/pin/in-flight/tenggang)
/// dilewati, bukan menghentikan loop — kalau tidak, satu blob terpin di posisi tertua akan
/// membekukan seluruh eviction.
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

/// Plafon TERPISAH untuk blob asal-lokal. Tanpa ini kekebalan lokal berubah jadi kebocoran:
/// direktori yang mayoritas asal-lokal tak pernah bisa turun di bawah cap total, dan sweeper
/// membuang blob orang tiap tick tanpa hasil. Di sini pin TETAP menang — artifact rilis yang
/// kita terbitkan sendiri asal-lokal DAN dipin, dan janji mirror lebih berat dari plafon.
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

// --- pin --------------------------------------------------------------------

/// Himpunan blob yang lapisan aplikasi nyatakan "jangan disapu". Sengaja file SENDIRI, bukan
/// field di `.meta`: pin boleh dipasang SEBELUM byte-nya ada (rekonsiliasi tak perlu tahu urutan
/// tarik), dan harus selamat dari `.meta` yang korup — kalau pin hidup di meta, satu sidecar
/// rusak membuat artifact rilis kehilangan kekebalannya diam-diam.
///
/// Namanya sengaja TIDAK menumpang `pins.rs` — modul itu pin KONTAK (auto-connect), ruang nama
/// yang sama sekali lain.
#[derive(Serialize, Deserialize, Default)]
struct BlobPinFile {
    #[serde(default)]
    pinned: std::collections::BTreeSet<String>,
}

pub(crate) struct BlobPinStore {
    path: PathBuf,
    pinned: std::collections::BTreeSet<String>,
}

/// `std::sync::Mutex`, bukan `tokio::sync::Mutex` seperti `node.pins`: sweeper jalan di
/// `spawn_blocking` dan harus membaca himpunan HIDUP tepat sebelum tiap penghapusan.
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

    /// `true` bila himpunannya benar-benar berubah.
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
                    tracing::warn!(error = %e, "gagal simpan blob_pins.json");
                }
            }
            Err(e) => tracing::warn!(error = %e, "gagal serialisasi blob_pins.json"),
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

// --- tick housekeeping ------------------------------------------------------

/// 300 detik, bukan 90 seperti `CUSTODY_TICK`: tick custody cepat karena ANTARAN-nya peka waktu,
/// sementara ini GC disk yang tidak — dan tiap tick men-`stat` direktori yang bisa berisi ribuan
/// berkas. Bukan kelipatan 90 juga, supaya dua scan `spawn_blocking` tak terkunci sefase.
const DEFAULT_BLOB_TICK_SECS: u64 = 300;

/// Bisa dipendekkan lewat `P2P_BLOB_TICK_SECS` HANYA demi uji e2e — asersi "sudah tersapu" tak
/// bisa menunggu dua tick lima menit di harness yang menyalakan container dari nol tiap kali.
/// Alasan yang sama dgn `P2P_BLOB_GRACE_MS`.
pub(crate) fn blob_tick_secs() -> u64 {
    env_u64("P2P_BLOB_TICK_SECS")
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_BLOB_TICK_SECS)
}

fn blob_tick() -> std::time::Duration {
    std::time::Duration::from_secs(blob_tick_secs())
}
/// `*.tmp` yatim yang lebih tua dari ini disapu — angka yang sama dgn `STALE_PART_MS` custody,
/// cuma pindah pemilik.
const STALE_TMP_MS: i64 = 3600 * 1000;

pub(crate) fn spawn_blob_housekeeping(node: crate::state::Node) {
    let tick = blob_tick();
    tokio::spawn(async move {
        loop {
            // Tidur DULU, kerja kemudian: saat boot direktori baru saja dibuka dan tak ada yang
            // perlu disapu, sementara `p2p:blob-pins:sync` (sisi Laravel) belum tentu sempat
            // memasang pin warisannya. Tick pertama yang menunggu adalah tick yang aman.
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
        // Adopsi DULU: tanpa `.meta`, blob warisan tak punya `adopted_at` dan tenggangnya tak
        // bisa dihitung — sweep di bawah akan menilainya dari mtime mentah.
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
                "blob: housekeeping periodik"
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

    /// Tulis blob nyata (byte + mime) tanpa lewat jalur jaringan.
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

        let got = store.get(&id).expect("meta harus ada");
        assert_eq!(got.origin, BlobOrigin::Remote);
        assert_eq!(got.received_at, NOW);
        assert_eq!(got.size, 4);
        // Jebakan `util::atomic_write`: kalau dipakai, ini akan menyisakan/menabrak `{id}.tmp`.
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

        // Menerima ulang byte yang asalnya dari kita TIDAK boleh mencabut kekebalannya.
        store.stamp(&id, BlobOrigin::Remote, NOW + 2);
        assert_eq!(store.get(&id).unwrap().origin, BlobOrigin::Local);
    }

    #[test]
    fn warisan_diadopsi_dgn_mtime_bukan_epoch_nol() {
        let store = BlobStore::new(tmp_dir("warisan")).unwrap();
        let id = put(&store, b"warisan");
        // Tanpa `.meta` sama sekali — persis keadaan direktori sebelum fitur ini.
        assert!(store.get(&id).is_none());

        let items = store.all(NOW);
        assert_eq!(items.len(), 1);
        let meta = &items[0].1;
        assert_eq!(meta.origin, BlobOrigin::Unknown);
        // Kalau mtime jatuh ke 0, umurnya jadi 56 tahun dan TTL 180 hari membunuhnya seketika.
        assert!(
            !is_expired(meta, NOW, DEFAULT_BLOB_TTL_SECS),
            "blob warisan tak boleh langsung kedaluwarsa"
        );
    }

    #[test]
    fn warisan_kebal_lru_selama_adopt_grace() {
        let store = BlobStore::new(tmp_dir("adopt")).unwrap();
        let id = put(&store, b"artifact lama");
        assert_eq!(store.adopt_legacy(NOW), 1);
        assert_eq!(store.adopt_legacy(NOW), 0, "adopsi harus idempoten");

        let meta = store.get(&id).unwrap();
        assert_eq!(meta.adopted_at, Some(NOW));
        // Tanpa tenggang adopsi ia sudah layak sapu (grace 0, umurnya 0 → lolos ambang).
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
        // cap 0 = "buang semua yang boleh dibuang" — memaksa keempat kekebalan diuji sekaligus.
        let n = evict_lru_until_under(&store, &pins, &inflight, NOW, 0, 60_000, 0);

        assert_eq!(n, 1, "hanya blob tua tak-kebal yang boleh hilang");
        assert!(!store.blob_path(&tua).unwrap().exists());
        for id in [&lokal, &terpin, &sibuk, &muda] {
            assert!(store.blob_path(id).unwrap().exists(), "id {id} harus selamat");
        }
    }

    #[test]
    fn evict_lru_urut_last_access_bukan_received_at() {
        let store = BlobStore::new(tmp_dir("urut")).unwrap();
        let lama_tapi_dibuka = put(&store, b"foto lama yang masih sering dilihat");
        let baru_tapi_didiamkan = put(&store, b"foto agak baru yang tak pernah dibuka");

        store.stamp(&lama_tapi_dibuka, BlobOrigin::Remote, NOW - 9_000_000);
        store.stamp(&baru_tapi_didiamkan, BlobOrigin::Remote, NOW - 5_000_000);
        // Sentuhan menaikkan yang tua ke atas antrean.
        store.fold_access(&HashMap::from([(lama_tapi_dibuka.clone(), NOW - 1_000)]));

        let pins = pins_of(&[]);
        let inflight = inflight_of(&[]);
        // Cap sedikit di bawah total → tepat SATU eviction, jadi yang diuji betul-betul
        // urutannya, bukan "semuanya kena".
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

        // ttl_secs = 0 → TTL mati sepenuhnya, tak ada yang tersapu.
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
        // Yatim seperti ini sudah bisa lahir hari ini: `send_blob` menulis `.mime` tanpa
        // memeriksa tulis blob-nya berhasil.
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

        // LRU biasa hanya bisa membuang yang asing — total tetap di atas cap. Tanpa plafon
        // lokal terpisah, inilah keadaan yang membuat sweeper churn tiap tick.
        evict_lru_until_under(&store, &pins, &inflight, NOW, 1024, 0, 0);
        assert!(!store.blob_path(&asing).unwrap().exists());
        assert_eq!(store.all(NOW).len(), 5, "lima blob lokal masih kebal LRU");

        // Plafon lokal-lah yang menurunkannya, tertua dulu.
        let n = evict_local_until_under(&store, &pins, &inflight, NOW, 8192, 0);
        assert_eq!(n, 3, "5×4096 harus turun ke ≤8192");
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
            "kuota harus menghitung sidecar & tmp juga, dapat {total}"
        );
        assert_eq!(store.all(NOW).len(), 1, "tmp bukan blob");
    }

    #[test]
    fn aritmetika_ambang_raksasa_tak_membungkus() {
        // Profil rilis daemons/p2p TANPA overflow-checks: `lru_key + grace` yang membungkus
        // akan menghasilkan angka kecil dan meloloskan blob yang seharusnya kebal.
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

        // `now` jauh di masa depan → semua tmp dianggap basi.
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
        assert!(!store.set(&id, true), "pin ulang bukan perubahan");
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
        assert_eq!(drained.len(), MAX_ATIME_ENTRIES, "peta tak boleh tumbuh bebas");
        assert!(drain_access(&map).is_empty(), "kuras harus mengosongkan");
        // Yang tertua yang dibuang, jadi sentuhan paling segar wajib selamat.
        let terbaru = id_of(&(MAX_ATIME_ENTRIES + 9).to_le_bytes());
        assert!(drained.contains_key(&terbaru));
    }
}
