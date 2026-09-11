//! Colekan kecil di kabel gossip: "ada yang baru di topic ini, tariklah sendiri".
//!
//! # Kenapa ada
//!
//! Muatan doc/feed yang melewati `GOSSIP_PAYLOAD_LIMIT` tak bisa disiarkan (frame ditolak dan
//! error tulisnya memutus koneksi — lihat `fabric::GOSSIP_WIRE_LIMIT`). Penggantinya selama
//! ini dorongan TERARAH lewat ALPN ke `online_peers ∪ topic_members`, di-cap 8. Itu cukup
//! untuk topic yang anggotanya dikenal lengkap (DChat 1:1 & grup, feed DMarket), tapi tidak
//! merambat: di swarm yang lebih besar dari derajat tetangga plumtree, anggota yang tak
//! dikenal penulis baru menyusul saat `NeighborUp` berikutnya.
//!
//! Sentinel memisahkan PEMBERITAHUAN dari MUATAN. Yang merambat lewat gossip cuma ~190 byte
//! (muat di frame, jadi plumtree menyebarkannya ke seluruh swarm); muatan penuhnya ditarik
//! tiap penerima lewat merge-sync/feed-sync yang sudah ada.
//!
//! # Kenapa aman untuk peer versi lama (ALPN tetap `/0`)
//!
//! Sentinel diawali `MAGIC` yang bukan magic chunk automerge dan bukan token JSON, jadi:
//! - jalur MergeDoc lama: `AutoCommit::load` gagal → `merge_and_emit` mengembalikan Err →
//!   pemanggilnya cuma `warn!`. Bahwa kegagalan itu TIDAK meninggalkan perubahan separuh jadi
//!   dibuktikan `doc::wire_tests::merge_gagal_tak_menerapkan_perubahan_parsial` — itu gerbang
//!   yang menentukan seluruh desain ini boleh aditif;
//! - jalur AppendFeed lama: `serde_json::from_slice::<FeedEvent>` gagal → `ingest_gossip`
//!   `return` diam-diam.
//!
//! # Yang TIDAK dijamin
//!
//! Sentinel tak ditandatangani. Satu sentinel palsu = dorongan dial terarah ke `from` yang
//! disebutnya. Yang menahannya: gerbang kontak/anggota di pemanggil, dedupe generasi,
//! debounce, TTL, dan jatah dial `catch_up_slots` — bukan kriptografi. Menandatanganinya
//! butuh kunci topic yang untuk doc opaque tak selalu ada di kernel.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Penanda kabel. `D` (0x44) sengaja: bukan `0x85` (magic chunk automerge) dan bukan `{`.
const MAGIC: &[u8] = b"DLSENT1\n";

/// Atap parse. Jauh di bawah `GOSSIP_PAYLOAD_LIMIT` — sentinel yang membengkak melewati ini
/// berarti ada yang salah, dan lebih baik dibuang daripada ikut menggemukkan frame.
pub(crate) const SENTINEL_MAX: usize = 512;

/// Umur sentinel. Plumtree bisa mengantar salinan terlambat, dan node yang baru bangun tak
/// boleh menarik gara-gara kabar basi.
const SENTINEL_TTL_MS: i64 = 60_000;

/// Satu tarikan menutupi semua perubahan dalam jendela ini: merge-sync/feed-sync selalu
/// menarik keadaan TERKINI, bukan perubahan ke-N. Tanpa ini, penerbitan beruntun (harness
/// `f3 --scenario=beban` menerbitkan 20 offer) melahirkan 20 dial per penerima.
pub(crate) const PULL_DEBOUNCE_MS: i64 = 3_000;

/// Jeda acak sebelum menarik. Rambatan plumtree di swarm kecil < 300 ms, jadi tanpa ini
/// N-1 penerima men-dial satu penulis nyaris berbarengan.
pub(crate) const PULL_JITTER_MS: u64 = 1_500;

/// Rem sisi PENULIS: burst tulis tak boleh melahirkan burst sentinel.
pub(crate) const EMIT_MIN_GAP_MS: i64 = 1_000;

/// Jeda sebelum percobaan tarik ke-2, ke-3, dan ke-4. Percobaan terakhir SENGAJA dialihkan
/// ke peer lain (lihat `fabric::handle_sentinel`): menarik dari penulis yang mati tak bisa
/// berhasil menurut konstruksi, sedangkan peer lain yang sudah memegang muatannya justru
/// pasti ada di kasus yang melahirkan fitur ini.
pub(crate) const PULL_RETRY_BACKOFF_MS: [u64; 3] = [2_000, 8_000, 30_000];

/// Indeks percobaan yang dialihkan ke peer LAIN (0-based: percobaan ke-4).
pub(crate) const PERCOBAAN_PEER_LAIN: usize = 3;

/// Atap ongkos dial yang boleh dilahirkan colekan, se-node dan BUTA terhadap pengantar.
///
/// Yang dilindungi jelas: **slot dial KITA**. Bukan korban — node yang di-dial N peer
/// sekaligus tak tertolong oleh ini, sebab tiap node menghitung embernya sendiri. Jangan
/// menjualnya sebagai anti-amplifikasi swarm.
///
/// Buta pengantar itu disengaja. Jatah per-`delivered_from` sempat dirancang lalu dibatalkan:
/// di topologi rantai/hub satu tetangga hulu adalah pengantar untuk hampir SEMUA colekan
/// menurut konstruksi (sampai 7 penulis berbeda di rantai 8), jadi ia memerahkan yang jujur;
/// dan ia bisa dijadikan senjata sensor — penyerang cukup menerbitkan colekan yang menghabiskan
/// jatah tetangga JUJUR kita, sesudah itu colekan penulis asli lewat jalur yang sama ikut mati.
pub(crate) const SENTINEL_DIAL_BURST: u32 = 8;
const SENTINEL_DIAL_REFILL_MS: i64 = 3_000;

/// Batas entri pembukuan in-memory (pola sama `MAX_ATIME_ENTRIES` di blob_store).
const MAX_STATE_ENTRIES: usize = 4096;

/// Mode topic apa adanya di kabel — sengaja string pendek, bukan angka, supaya log terbaca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SentinelMode {
    #[serde(rename = "doc")]
    Doc,
    #[serde(rename = "feed")]
    Feed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Sentinel {
    /// Versi wire. Penerima menolak yang tak dikenal ketimbang menebak.
    pub(crate) v: u8,
    pub(crate) m: SentinelMode,
    /// Topic hex — divalidasi terhadap topic reader yang menerimanya.
    pub(crate) t: String,
    /// endpoint_id PENULIS. Inti desainnya: `msg.delivered_from` cuma tetangga plumtree yang
    /// meneruskan, bukan pihak yang punya muatannya.
    pub(crate) f: String,
    /// Penanda generasi (16 hex). Dipakai membuang salinan kembar tanpa men-dial apa pun.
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
    // Serialisasi sentinel tak bisa gagal (semua field skalar/String), tapi kalau toh gagal,
    // amplop kosong lebih baik daripada panik di jalur tulis.
    out.extend_from_slice(&serde_json::to_vec(&s).unwrap_or_default());
    out
}

/// Parse + semua penolakan yang bisa diputuskan TANPA melihat keadaan node.
///
/// `mode`/`topic` adalah milik reader yang menerimanya: satu id topic bisa di-subscribe
/// dengan mode berbeda di node berbeda, dan sentinel yang menyeberang mode tak punya arti.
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
    // Kabar dari masa depan sama mencurigakannya dgn kabar basi — jam peer bisa meleset, dan
    // stempel jauh ke depan akan membuat entri debounce tak pernah kedaluwarsa.
    if (now_ms - s.ts).abs() > SENTINEL_TTL_MS {
        return None;
    }
    Some(s)
}

/// Pembukuan colekan: apa yang sudah kita lihat, dan kapan terakhir kita menarik/menyiarkan.
///
/// Sengaja in-memory dan tanpa lock sendiri (pemanggil memegang `Mutex` milik `Node`):
/// kehilangannya saat restart cuma berarti satu tarikan ekstra, dan mempersistnya menambah
/// I/O di jalur panas tanpa membeli apa pun.
pub(crate) struct SentinelState {
    /// `(topic, from)` → generasi terakhir yang sudah kita tarik/lihat.
    seen: HashMap<(String, String), String>,
    /// `(topic, from)` → kapan terakhir kita men-dial penulis itu untuk topic itu.
    pulled_at: HashMap<(String, String), i64>,
    /// `(topic, from)` → (generasi, kapan dijadwalkan) untuk tarikan TERTUNDA. Ada supaya
    /// colekan yang tertahan tidak hilang begitu saja, dan supaya satu jadwal saja yang hidup
    /// per pasangan. Stempel waktunya dipakai `prune` supaya yang diusir selalu yang tertua,
    /// bukan sembarang kunci — `keys().next()` bisa mengusir entri milik rantai retry
    /// berumur puluhan detik yang justru masih relevan.
    pending: HashMap<(String, String), (String, i64)>,
    /// `(topic, from)` yang tarikannya SEDANG berjalan (termasuk selagi menunggu backoff
    /// retry). Ini satu-satunya eksklusi mutual: kalau perannya dipegang `seen`+`pulled_at`
    /// saja, begitu `prune` mengusir keduanya di tengah dial, colekan
    /// berikutnya melahirkan task kedua untuk pasangan yang sama.
    inflight: HashSet<(String, String)>,
    /// `(topic, from, gen)` → berapa percobaan yang SUDAH gagal untuk generasi itu. Dikunci
    /// pada generasi, bukan pasangan: generasi baru berhak atas anggaran percobaannya sendiri.
    attempts: HashMap<(String, String, String), usize>,
    /// `topic` → kapan terakhir KITA menyiarkan sentinel.
    emitted_at: HashMap<String, i64>,
    /// `topic` → generasi yang UTANG disiarkan karena kena rem sisi penulis.
    emit_owed: HashMap<String, String>,
    /// Ember token colekan→dial (lihat `SENTINEL_DIAL_BURST`).
    tokens: u32,
    /// Kapan token terakhir bertambah. `None` = belum pernah dipakai (ember penuh).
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

/// Apa yang harus dilakukan tarikan tertunda saat gilirannya tiba.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LanjutTarik {
    /// Mulai menarik generasi ini sekarang.
    Mulai(String),
    /// Ember token kosong — tunggu sekian milidetik lalu tanya lagi. BUKAN pembatalan.
    Tunggu(u64),
}

/// Rencana percobaan berikutnya sesudah satu tarikan gagal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RencanaUlang {
    pub(crate) jeda_ms: u64,
    /// Indeks percobaan yang akan dijalankan (0-based). `PERCOBAAN_PEER_LAIN` = alihkan sasaran.
    pub(crate) percobaan: usize,
    /// Generasi yang akan ditarik — bisa LEBIH BARU dari yang barusan gagal.
    pub(crate) gen: String,
}

/// Hasil keputusan tarik. `Nanti` membawa jeda dalam milidetik.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PullDecision {
    Sekarang,
    Nanti(u64),
    Lewati,
}

/// Hasil keputusan siar. Sama polanya: yang tertahan dijadwalkan, bukan dibuang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmitDecision {
    Sekarang,
    Nanti(u64),
    Lewati,
}

impl SentinelState {
    /// Putuskan apa yang harus dilakukan dengan satu colekan.
    ///
    /// Pemangkasnya berlapis, tapi **tak satu pun boleh membuang colekan tanpa jejak**. Itu
    /// pelajaran mahal: doc = snapshot kumulatif dan feed-sync menukar inventory penuh, jadi
    /// tulisan yang tarikannya hilang akan sembuh sendiri saat ada tulisan BERIKUTNYA — yang
    /// benar-benar hilang selalu tulisan TERAKHIR sebelum hening, dan itu justru yang paling
    /// terlihat pemakai. Tak ada anti-entropy periodik di kernel yang akan menambalnya.
    ///
    /// 1. generasi yang sama sudah pernah ditarik (plumtree mengantar salinan kembar dalam
    ///    hitungan milidetik) → `Lewati`, nol dial;
    /// 2. sudah ada tarikan tertunda untuk pasangan ini → catat generasi terbaru, `Lewati`
    ///    (jadwalnya yang akan mengambilnya);
    /// 3. tarikan untuk pasangan ini SEDANG berjalan → catat generasi, `Lewati` (rantai yang
    ///    berjalan akan mengambilnya saat selesai lewat `sukses_tarik`);
    /// 4. baru saja menarik dari penulis itu → `Nanti(sisa jendela)`, BUKAN dibuang;
    /// 5. ember token dial kosong → `Nanti(sisa isi ulang)`, juga bukan dibuang;
    /// 6. selain itu `Sekarang`.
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
        // Eksklusi mutual DULU, sebelum `pulled_at`: selama rantai retry hidup, `pulled_at`
        // bisa saja sudah basi (percobaan ke-4 datang 40 detik sesudah percobaan pertama) dan
        // tanpa cek ini colekan baru akan melahirkan rantai kedua yang menggedor pintu sama.
        if self.inflight.contains(&key) {
            self.catat_tertunda(key, gen, now_ms);
            return PullDecision::Lewati;
        }
        if self.pending.contains_key(&key) {
            // Jadwal yang sudah ada akan menarik keadaan TERKINI, jadi cukup perbarui
            // generasi yang ia wakili — stempel waktunya SENGAJA dipertahankan supaya colekan
            // beruntun tak bisa mendorong jadwalnya mundur terus-menerus.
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

    /// Dipanggil tarikan TERTUNDA saat gilirannya tiba.
    ///
    /// `gen_cadangan` dipakai kalau entri `pending`-nya sudah diusir `prune`. Kalau fungsi ini
    /// mengembalikan `Option` dan pemanggilnya berhenti saat `None`, itu salah: dengan `inflight`
    /// sebagai penjaga, tak ada task lain yang mungkin mengambilnya, jadi `None` cuma berarti
    /// "terusir" dan berhenti di situ sama dengan membuang colekan diam-diam.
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
            // Ember kosong: kembalikan jadwalnya utuh dan suruh pemanggil bertanya lagi.
            self.catat_tertunda(key, &gen, now_ms);
            return LanjutTarik::Tunggu(sisa);
        }
        self.mulai(key, &gen, now_ms);
        LanjutTarik::Mulai(gen)
    }

    /// Tarikan gagal/timeout. Mengembalikan rencana percobaan berikutnya, atau `None` kalau
    /// anggaran generasi ini habis DAN tak ada generasi lebih baru yang menunggu.
    ///
    /// Tiga hal yang tidak boleh berubah di sini:
    /// - `pending` diisi dengan `or_insert`, bukan `insert` — kalau `decide_pull` sempat
    ///   menaruh generasi yang lebih baru selagi dial berjalan, generasi lama tak boleh
    ///   menimpanya;
    /// - `pulled_at` DIPERBARUI, tidak dihapus. Menghapusnya tak membeli apa pun (cek
    ///   `pending` mendahului cek `pulled_at`) tapi membuka pintu: colekan generasi baru yang
    ///   datang tepat sesudah kegagalan akan melihat semua peta kosong dan men-dial serentak
    ///   dengan backoff yang sedang berjalan;
    /// - saat anggaran habis, `pending` hanya boleh dibuang kalau isinya masih generasi yang
    ///   sama. Kalau lebih baru, rantainya diteruskan untuk generasi itu — membuangnya persis
    ///   "colekan dibuang tanpa jejak" pada tulisan terakhir sebelum hening.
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

        // Generasi yang lebih baru menunggu → rantai lanjut untuk generasi itu, dengan
        // anggaran percobaannya sendiri (kunci attempts memuat gen).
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
                // Anggaran habis dan tak ada yang lebih baru: lepaskan semuanya supaya colekan
                // di masa depan mulai bersih.
                self.inflight.remove(&key);
                self.pending.remove(&key);
                self.attempts.remove(&kunci_gen);
                None
            }
        }
    }

    /// Tarikan berhasil. Mengembalikan generasi yang menyusul selagi kita menarik (kalau ada) —
    /// pemanggil wajib memutar rantainya sekali lagi untuk itu, sebab colekan tsb bisa mewakili
    /// tulisan yang mendarat SESUDAH snapshot yang barusan kita ambil.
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

    /// Lepaskan pasangan ini tanpa syarat — dipakai jalur keluar yang BUKAN sukses maupun
    /// habis-anggaran (mis. tak ada peer lain untuk percobaan terakhir).
    ///
    /// Wajib ada dan wajib tanpa syarat: `inflight` yang bocor berarti pasangan
    /// `(topic, penulis)` itu tak pernah bisa ditarik lagi SEUMUR PROSES — `decide_pull` akan
    /// menjawab `Lewati` selamanya. Memakai `sukses_tarik` di jalur ini pernah salah persis
    /// karena itu: kalau `pending` kebetulan memuat generasi lain, ia mengembalikan `Some` dan
    /// justru MEMPERTAHANKAN `inflight` untuk rantai yang sudah berhenti.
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

    /// Ambil satu token dial. `Err(sisa_ms)` = ember kosong, sekian lama lagi terisi.
    fn ambil_token(&mut self, now_ms: i64) -> Result<(), u64> {
        // `last` dijepit ke depan supaya tak pernah lebih tertinggal dari waktu yang
        // dibutuhkan untuk mengisi ember penuh. Tanpa jepitan ini, `.min(BURST)` di bawah
        // justru melahirkan cacat: sesudah node diam satu jam, `last` basi satu jam, jadi TIAP
        // panggilan menghitung kenaikan penuh dan mengisi ember lagi sementara `token_at` cuma
        // maju 24 detik per panggilan — badai colekan sesudah masa diam bisa meloloskan ratusan
        // dial, bukan 8. Ini akibat langsung dari saturasi yang ditambahkan untuk menutup
        // pemotongan `as u32`; dua penjaga yang masing-masing benar bisa saling merusak.
        let last = *self.token_at.get_or_insert(now_ms);
        let paling_lama = i64::from(SENTINEL_DIAL_BURST) * SENTINEL_DIAL_REFILL_MS;
        let last = last.max(now_ms - paling_lama);
        let lewat = (now_ms - last).max(0);
        // Dijenuhkan di plafon ember SEBELUM `as u32`. Tanpa `.min()`, jeda yang sangat panjang
        // (jam melompat, proses tidur berbulan-bulan) membuat hasil bagi melewati `u32::MAX` dan
        // `as` MEMOTONG diam-diam — bisa jadi angka kecil, bahkan nol. Profil release daemon ini
        // tanpa `overflow-checks`, jadi kelas kesalahan begini lolos di produksi sementara test
        // (yang menyalakannya) tetap hijau; pelajaran `20260815` yang tak perlu diulang.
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

    /// Rem sisi penulis — sama prinsipnya: yang tertahan DIJADWALKAN, bukan dibuang. Tulis
    /// kedua dalam satu detik dulu tak melahirkan colekan sama sekali; kalau tak ada tulis
    /// ketiga, perubahannya berhenti merambat.
    pub(crate) fn decide_emit(&mut self, topic: &str, gen: &str, now_ms: i64) -> EmitDecision {
        if let Some(last) = self.emitted_at.get(topic) {
            let lewat = now_ms - *last;
            if lewat < EMIT_MIN_GAP_MS {
                let sudah_terjadwal = self.emit_owed.contains_key(topic);
                self.emit_owed.insert(topic.to_string(), gen.to_string());
                self.prune();
                return if sudah_terjadwal {
                    EmitDecision::Lewati // jadwal yang ada akan menyiarkan generasi terbaru
                } else {
                    EmitDecision::Nanti((EMIT_MIN_GAP_MS - lewat) as u64)
                };
            }
        }
        self.emitted_at.insert(topic.to_string(), now_ms);
        self.prune();
        EmitDecision::Sekarang
    }

    /// Dipanggil siaran TERTUNDA saat gilirannya tiba.
    pub(crate) fn ambil_utang_siar(&mut self, topic: &str, now_ms: i64) -> Option<String> {
        let gen = self.emit_owed.remove(topic)?;
        self.emitted_at.insert(topic.to_string(), now_ms);
        Some(gen)
    }

    /// Batalkan pencatatan siaran — dipakai kalau siarannya ternyata tak jadi terjadi (topic
    /// tak ada di registry, atau broadcast gagal), supaya jendela 1 detik tak terpakai untuk
    /// sesuatu yang tak pernah keluar.
    pub(crate) fn batalkan_siaran(&mut self, topic: &str) {
        self.emitted_at.remove(topic);
    }

    /// Buang entri paling lama begitu melewati plafon. Tanpa ini peta tumbuh seumur proses —
    /// pelajaran `MAX_BACKOFF_ENTRIES` (custody) dan `MAX_ATIME_ENTRIES` (blob_store).
    fn prune(&mut self) {
        // Yang diusir WAJIB yang tertua, bukan `keys().next()` yang buta umur: entri milik
        // rantai retry berumur puluhan detik, jadi dengan pemilihan acak justru merekalah yang
        // paling sering jadi korban — dan hilangnya jadwal berarti hilangnya colekan.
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
        let s = parse(&b, SentinelMode::Doc, &topik(), 1200).expect("harus terbaca");
        assert_eq!(s.v, 1);
        assert_eq!(s.f, penulis());
        assert_eq!(s.g, "0123456789abcdef");
    }

    #[test]
    fn muat_jauh_di_bawah_batas_frame() {
        // Ukuran terburuk: topic 64 hex + endpoint 64 hex + generasi 16 hex.
        let b = encode(SentinelMode::Feed, &topik(), &penulis(), "0123456789abcdef", 1_786_000_000_000);
        assert!(b.len() <= SENTINEL_MAX, "sentinel {} byte", b.len());
        assert!(
            b.len() < GOSSIP_PAYLOAD_LIMIT / 4,
            "sentinel harus jauh di bawah batas frame, bukan pas-pasan ({} byte)",
            b.len()
        );
    }

    #[test]
    fn peer_lama_menjatuhkannya_dengan_bersih() {
        let b = encode(SentinelMode::Doc, &topik(), &penulis(), "abc", 1000);
        // Jalur MergeDoc lama: bukan chunk automerge yang sah.
        assert!(
            automerge::AutoCommit::load(&b).is_err(),
            "sentinel tak boleh terbaca sbg snapshot automerge"
        );
        // Jalur AppendFeed lama: bukan JSON sama sekali, jadi `from_slice` gagal & di-`return`.
        assert!(serde_json::from_slice::<serde_json::Value>(&b).is_err());
    }

    #[test]
    fn muatan_sah_tak_pernah_terbaca_sentinel() {
        // Snapshot automerge NYATA.
        let mut doc = automerge::AutoCommit::new();
        {
            use automerge::transaction::Transactable;
            doc.put(automerge::ROOT, "k", "v").unwrap();
        }
        assert!(!is_sentinel(&doc.save()));
        // FeedEvent NYATA (bentuk JSON).
        assert!(!is_sentinel(br#"{"app":"dmarket","feed_id":"aa","event_id":"bb"}"#));
        // Dan payload ephemeral acak.
        assert!(!is_sentinel(&[0u8, 1, 2, 3]));
    }

    #[test]
    fn penolakan_yang_tak_butuh_keadaan_node() {
        let t = topik();
        let ok = encode(SentinelMode::Doc, &t, &penulis(), "abc", 1000);
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000).is_some());

        // mode berbeda dari reader lokal
        assert!(parse(&ok, SentinelMode::Feed, &t, 1000).is_none());
        // topic berbeda dari reader lokal (sentinel nyasar / dipalsukan)
        assert!(parse(&ok, SentinelMode::Doc, &"c3".repeat(32), 1000).is_none());
        // basi & dari masa depan
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000 + SENTINEL_TTL_MS + 1).is_none());
        assert!(parse(&ok, SentinelMode::Doc, &t, 1000 - SENTINEL_TTL_MS - 1).is_none());
        // versi tak dikenal
        let mut v2 = ok.clone();
        let pos = v2.windows(5).position(|w| w == b"\"v\":1").expect("field v");
        v2[pos + 4] = b'9';
        assert!(parse(&v2, SentinelMode::Doc, &t, 1000).is_none());
        // `f` bukan endpoint_id
        let palsu = encode(SentinelMode::Doc, &t, "pendek", "abc", 1000);
        assert!(parse(&palsu, SentinelMode::Doc, &t, 1000).is_none());
        // kepanjangan
        let gemuk = encode(SentinelMode::Doc, &"d4".repeat(400), &penulis(), "abc", 1000);
        assert!(parse(&gemuk, SentinelMode::Doc, &"d4".repeat(400), 1000).is_none());
        // bukan sentinel sama sekali
        assert!(parse(b"{}", SentinelMode::Doc, &t, 1000).is_none());
    }

    #[test]
    fn dedupe_generasi_memangkas_salinan_kembar() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // Plumtree mengantar salinan yang sama lewat beberapa tetangga — nol dial tambahan.
        for i in 1..8 {
            assert_eq!(
                st.decide_pull(&t, &f, "gen-1", i * 10),
                PullDecision::Lewati,
                "salinan kembar tak boleh menarik"
            );
        }
    }

    /// Colekan yang kena debounce wajib DIJADWALKAN ulang, bukan dibuang. Salinan kembar
    /// plumtree datang dalam hitungan MILIDETIK, bukan detik, jadi "nanti akan datang lagi"
    /// itu fiksi — kalau dibuang begitu saja, yang hilang adalah tulisan TERAKHIR sebelum
    /// hening, justru yang paling terlihat pemakai.
    #[test]
    fn colekan_yang_kena_debounce_dijadwalkan_bukan_dibuang() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // Tarikannya SELESAI — jendela debounce baru relevan sesudah ini. Selagi berjalan,
        // yang menahan adalah `inflight` (lihat `inflight_mencegah_task_kedua_walau_penanda_hilang`).
        assert_eq!(st.sukses_tarik(&t, &f, "gen-1"), None);

        // Generasi BEDA dalam jendela debounce → dijadwalkan dgn sisa jendelanya.
        let d = st.decide_pull(&t, &f, "gen-2", 1000);
        assert_eq!(d, PullDecision::Nanti((PULL_DEBOUNCE_MS - 1000) as u64));

        // Colekan berikutnya selagi jadwal itu hidup cuma memperbarui generasinya — satu
        // jadwal saja per pasangan, bukan satu task per colekan.
        assert_eq!(st.decide_pull(&t, &f, "gen-3", 1100), PullDecision::Lewati);

        // Saat gilirannya tiba, yang ditarik adalah generasi TERBARU yang terkumpul.
        assert_eq!(
            st.lanjutkan_tertunda(&t, &f, "gen-2", PULL_DEBOUNCE_MS),
            LanjutTarik::Mulai("gen-3".to_string())
        );
    }

    /// Tarikan yang GAGAL dijadwalkan ulang dengan backoff, dan percobaan terakhir dialihkan
    /// ke peer lain — sekadar "melupakan penanda" dan berharap ada colekan susulan itu fiksi,
    /// karena salinan kembar plumtree habis dalam hitungan milidetik.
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
        assert_eq!(jeda, PULL_RETRY_BACKOFF_MS.to_vec(), "backoff naik bertahap");
        assert_eq!(
            percobaan,
            vec![1, 2, PERCOBAAN_PEER_LAIN],
            "percobaan terakhir yang dialihkan ke peer lain"
        );
        // Rantai berakhir → pembukuannya bersih, colekan masa depan mulai dari nol.
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert!(!st.pending.contains_key(&(t.clone(), f.clone())));
        assert_eq!(
            st.decide_pull(&t, &f, "gen-1", now + PULL_DEBOUNCE_MS),
            PullDecision::Sekarang
        );
    }

    /// Kegagalan TIDAK boleh membuka pintu dial sebelum backoff-nya jalan. Ini yang membuat
    /// `pulled_at` diperbarui (bukan dihapus) dan `pending` diisi: colekan generasi baru yang
    /// datang tepat sesudah kegagalan harus menempel pada jadwal yang ada, bukan melahirkan
    /// dial kedua yang berbarengan dengan backoff.
    #[test]
    fn gagal_tarik_tak_membuka_dial_sebelum_backoff() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert!(st.gagal_tarik(&t, &f, "gen-1", 100).is_some());
        assert_eq!(
            st.decide_pull(&t, &f, "gen-2", 110),
            PullDecision::Lewati,
            "generasi baru menempel pada jadwal yang ada, bukan men-dial sendiri"
        );
        assert_eq!(
            st.decide_pull(&t, &f, "gen-3", 10_000),
            PullDecision::Lewati,
            "walau debounce sudah lewat, rantai yang hidup tetap memegang eksklusinya"
        );
    }

    /// Generasi yang lebih baru tak boleh tertimpa generasi lama yang barusan gagal
    /// (`or_insert`, bukan `insert`) — dan rantainya harus BERALIH ke generasi baru itu.
    #[test]
    fn gagal_tarik_beralih_ke_generasi_lebih_baru() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        // Colekan gen-2 tiba selagi dial gen-1 berjalan.
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        let r = st.gagal_tarik(&t, &f, "gen-1", 100).expect("rantai lanjut");
        assert_eq!(r.gen, "gen-2", "yang dikejar generasi terbaru");
        assert_eq!(r.percobaan, 0, "generasi baru dapat anggaran percobaannya sendiri");
    }

    /// Pelanggaran invarian yang paling gawat: rantai yang anggarannya habis tak boleh
    /// membuang `pending` yang isinya LEBIH BARU — itu persis "tulisan terakhir sebelum
    /// hening" yang hilang tanpa jejak.
    #[test]
    fn rantai_berakhir_tak_membuang_pending_yang_lebih_baru() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        let mut now = 100;
        // Habiskan anggaran gen-1.
        for _ in 0..PULL_RETRY_BACKOFF_MS.len() {
            let r = st.gagal_tarik(&t, &f, "gen-1", now).expect("masih ada jatah");
            now += r.jeda_ms as i64;
        }
        // Colekan baru tiba tepat sebelum percobaan terakhir gagal.
        assert_eq!(st.decide_pull(&t, &f, "gen-9", now), PullDecision::Lewati);
        let r = st
            .gagal_tarik(&t, &f, "gen-1", now + 1)
            .expect("ada yang lebih baru → rantai WAJIB lanjut, bukan berakhir");
        assert_eq!(r.gen, "gen-9");
    }

    /// Sukses pun tak boleh menelan colekan yang menyusul selagi kita menarik: colekan itu bisa
    /// mewakili tulisan yang mendarat SESUDAH snapshot yang barusan diambil.
    #[test]
    fn sukses_mengembalikan_generasi_yang_menyusul() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        assert_eq!(
            st.sukses_tarik(&t, &f, "gen-1").as_deref(),
            Some("gen-2"),
            "yang menyusul wajib diputar sekali lagi"
        );
        // Putaran kedua selesai tanpa ada yang menyusul → rantai boleh berakhir & bersih.
        assert_eq!(st.sukses_tarik(&t, &f, "gen-2"), None);
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert!(!st.pending.contains_key(&(t, f)));
    }

    /// `inflight` adalah eksklusi mutual, dan ia harus bertahan walau `prune` mengusir
    /// penanda `seen`/`pulled_at` di tengah dial — tanpanya, jendela itu melahirkan task
    /// kedua untuk pasangan yang sama.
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
            "tanpa inflight, ini akan jadi Sekarang → dua rantai menggedor pintu yang sama"
        );
    }

    /// Ember token: melindungi slot dial KITA. Yang kehabisan token DIJADWALKAN, tak dibuang.
    #[test]
    fn ember_token_menjadwalkan_bukan_membuang() {
        let mut st = SentinelState::default();
        let t = topik();
        // Habiskan burst dengan penulis berbeda-beda (tiap pasangan punya jatah debounce sendiri).
        for i in 0..SENTINEL_DIAL_BURST {
            assert_eq!(
                st.decide_pull(&t, &format!("{i:064x}"), "g", 0),
                PullDecision::Sekarang
            );
        }
        let habis = st.decide_pull(&t, &"ff".repeat(32), "g", 0);
        assert!(
            matches!(habis, PullDecision::Nanti(ms) if ms > 0),
            "ember kosong harus MENJADWALKAN, bukan Lewati — dapat {habis:?}"
        );
        // Dan jadwalnya benar-benar tercatat, bukan cuma angka yang dikembalikan.
        assert!(st.pending.contains_key(&(t.clone(), "ff".repeat(32))));

        // Sesudah waktu isi ulang lewat, tarikan tertunda itu dapat izin jalan.
        let lanjut = st.lanjutkan_tertunda(&t, &"ff".repeat(32), "g", SENTINEL_DIAL_REFILL_MS + 1);
        assert_eq!(lanjut, LanjutTarik::Mulai("g".to_string()));
    }

    /// `inflight` yang bocor mengunci pasangan `(topic, penulis)` SEUMUR PROSES — `decide_pull`
    /// menjawab `Lewati` selamanya. Jalur keluar yang bukan sukses/habis-anggaran karena itu
    /// wajib memakai `lepaskan`, dan `lepaskan` wajib tanpa syarat: memakai `sukses_tarik` di
    /// sana pernah salah persis karena ia MEMPERTAHANKAN `inflight` bila `pending` kebetulan
    /// memuat generasi lain.
    #[test]
    fn lepaskan_membuka_kunci_walau_ada_generasi_menunggu() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 50), PullDecision::Lewati);
        // Inilah jebakannya: `sukses_tarik` di sini justru MENAHAN kuncinya.
        assert_eq!(st.sukses_tarik(&t, &f, "gen-1").as_deref(), Some("gen-2"));
        assert!(st.inflight.contains(&(t.clone(), f.clone())));

        st.lepaskan(&t, &f);
        assert!(!st.inflight.contains(&(t.clone(), f.clone())));
        assert_eq!(
            st.decide_pull(&t, &f, "gen-3", 60_000),
            PullDecision::Sekarang,
            "sesudah dilepas, pasangan ini harus bisa ditarik lagi"
        );
    }

    /// Ember tak boleh melimpah lewat `as u32` yang memotong diam-diam saat jeda sangat panjang
    /// (jam melompat / proses tidur). Di profil release daemon ini `overflow-checks` mati, jadi
    /// kesalahan begini tak akan berteriak di produksi.
    #[test]
    fn ember_tak_jebol_saat_jeda_ekstrem() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_pull(&t, &penulis(), "g", 0), PullDecision::Sekarang);
        // Lompatan waktu yang hasil baginya jauh melewati u32::MAX.
        assert!(st.ambil_token(i64::MAX / 2).is_ok());
        assert!(
            st.tokens < SENTINEL_DIAL_BURST,
            "sesudah mengambil satu token, ember tak boleh tetap penuh (={})",
            st.tokens
        );
        assert!(st.tokens <= SENTINEL_DIAL_BURST, "ember tak boleh melewati plafon");
    }

    /// Sesudah node lama diam, ember tak boleh terisi ULANG penuh di SETIAP panggilan.
    /// Cacat aslinya: `token_at` cuma maju `naik * REFILL` (24 detik) sementara jam sudah maju
    /// sejam, jadi tiap panggilan berikutnya menghitung kenaikan penuh lagi — badai colekan
    /// sesudah masa diam meloloskan ratusan dial, bukan 8. Test satu-pengambilan buta thd ini.
    #[test]
    fn ember_tak_terisi_ulang_penuh_tiap_panggilan_sesudah_diam() {
        let mut st = SentinelState::default();
        // Pakai ember habis lalu diamkan lama.
        for _ in 0..SENTINEL_DIAL_BURST {
            st.ambil_token(0).expect("burst awal");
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
            "sesudah diam sejam, satu titik waktu hanya boleh meloloskan seburst ({lolos} lolos)"
        );
    }

    /// Entri `pending` yang diusir `prune` tak boleh menghentikan rantai — pemanggil memakai
    /// generasi cadangannya sendiri.
    #[test]
    fn pending_terusir_tak_menghentikan_rantai() {
        let mut st = SentinelState::default();
        let (t, f) = (topik(), penulis());
        assert_eq!(st.decide_pull(&t, &f, "gen-1", 0), PullDecision::Sekarang);
        assert_eq!(st.decide_pull(&t, &f, "gen-2", 10), PullDecision::Lewati);
        st.pending.remove(&(t.clone(), f.clone())); // seolah-olah terusir prune
        assert_eq!(
            st.lanjutkan_tertunda(&t, &f, "gen-2", 20),
            LanjutTarik::Mulai("gen-2".to_string()),
            "jadwal yang hilang bukan alasan berhenti"
        );
    }

    /// `prune` mengusir jadwal TERTUA, bukan sembarang kunci. Dengan `keys().next()` entri
    /// milik rantai retry (berumur puluhan detik) justru jadi korban paling sering.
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
        assert!(!st.pending.contains_key(&tertua), "yang tertua harus pergi");
        assert!(st.pending.contains_key(&termuda), "yang termuda harus bertahan");
    }

    #[test]
    fn penulis_berbeda_tak_saling_menahan() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_pull(&t, &penulis(), "g", 0), PullDecision::Sekarang);
        assert_eq!(
            st.decide_pull(&t, &"e5".repeat(32), "g", 1),
            PullDecision::Sekarang,
            "penulis lain punya jatahnya sendiri"
        );
    }

    #[test]
    fn rem_sisi_penulis_menahan_burst_tanpa_menelan_yang_terakhir() {
        let mut st = SentinelState::default();
        let t = topik();
        assert_eq!(st.decide_emit(&t, "g1", 0), EmitDecision::Sekarang);
        // Tulis kedua dalam jendela rem: DIJADWALKAN, bukan hilang.
        assert_eq!(
            st.decide_emit(&t, "g2", 200),
            EmitDecision::Nanti((EMIT_MIN_GAP_MS - 200) as u64)
        );
        // Tulis ketiga selagi jadwal hidup cuma memperbarui generasi yang diwakilinya.
        assert_eq!(st.decide_emit(&t, "g3", 300), EmitDecision::Lewati);
        assert_eq!(
            st.ambil_utang_siar(&t, EMIT_MIN_GAP_MS).as_deref(),
            Some("g3"),
            "yang disiarkan generasi TERAKHIR, bukan yang tertua"
        );
        assert!(st.ambil_utang_siar(&t, EMIT_MIN_GAP_MS).is_none());
        assert_eq!(
            st.decide_emit(&"f6".repeat(32), "g", 0),
            EmitDecision::Sekarang,
            "topic lain tak ikut terem"
        );
    }

    /// Siaran yang ternyata tak jadi terjadi (topic tak ter-subscribe / broadcast gagal) tak
    /// boleh memakan jendela rem 1 detik.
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
            // Sekalian tumbuhkan jalur tertunda: satu penulis yang colekannya beruntun.
            st.decide_pull(&topik(), &format!("{i:064x}"), "g2", i as i64);
        }
        assert!(st.pulled_at.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.seen.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.emitted_at.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.pending.len() <= MAX_STATE_ENTRIES + 1);
        assert!(st.emit_owed.len() <= MAX_STATE_ENTRIES + 1);
    }
}
