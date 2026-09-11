//! `Node` — state kernel dibagi ke semua handler HTTP & protocol ALPN. Field generik
//! saja: transport, presence, kripto, dan store tiap pipa (mailbox/doc/feed/stream). Tak ada
//! field domain (chat/agent/marketplace) — kernel buta arti payload.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use iroh::Endpoint;
use iroh_gossip::{api::GossipSender, net::Gossip};
use serde::Serialize;
use tokio::sync::{broadcast, Mutex, Semaphore};
use x25519_dalek::StaticSecret;

use crate::contacts::ContactStore;
use crate::doc::DocStore;
use crate::feed::FeedStore;
use crate::mailbox::{MailboxInboxStore, MailboxOutboxStore, SeenSet};
use crate::pins::PinStore;
use crate::trust::TrustStore;

/// Mode rekonsiliasi/persistensi transport — ortogonal thd domain. Dipilih PEMANGGIL
/// saat subscribe. Kernel tak pernah tahu topic ini "chat"/"dmarket".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TopicMode {
    /// Broadcast ephemeral opaque, tak dipersist, tak ada catch-up.
    Ephemeral,
    /// Shared state LWW-CRDT (Automerge) opaque, catch-up full-snapshot merge.
    MergeDoc,
    /// Shared state append-only content-addressed fork-aware, catch-up inventory.
    AppendFeed,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct NeighborInfo {
    pub(crate) endpoint_id: String,
    pub(crate) name: Option<String>,
    pub(crate) last_seen: i64,
}

/// Status koneksi keep-alive kontak auto-connect (pin). `connected` = ada koneksi iroh
/// yang SEDANG hidup (dijaga `spawn_pin_keepalive`), bukan sekadar metadata ke-sync.
#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct PinLink {
    pub(crate) connected: bool,
    pub(crate) last_ok: i64,
    pub(crate) path: String,
}

/// Satu entri `topic_members`. `tepercaya` menentukan apakah peer ini boleh dipakai sebagai
/// dasar MEN-DIAL pihak lain (gerbang colekan sentinel), bukan sekadar jadi sasaran dorongan.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TopicMember {
    pub(crate) last_seen: i64,
    pub(crate) tepercaya: bool,
}

#[derive(Clone)]
pub(crate) struct Node {
    pub(crate) endpoint: Endpoint,
    pub(crate) gossip: Gossip,
    pub(crate) self_id: String,
    pub(crate) config_path: PathBuf,

    /// Sinyal "config.json baru ditulis" (mis. `writeDaemonConfig()` Laravel diikuti nudge
    /// `POST /config/nickname/refresh`). Dipakai `spawn_directory_bootstrap` untuk BANGUN
    /// SEGERA saat `presence_url` akhirnya tersedia — di fresh container config ditulis
    /// belasan s/d ratusan detik SETELAH p2pd boot (race non-deterministik, bergantung beban
    /// boot Laravel), jadi menunggu event jauh lebih andal dari budget waktu tetap. Buta
    /// domain: sekadar "config berubah", bukan semantik apa pun.
    pub(crate) config_ready: Arc<tokio::sync::Notify>,

    /// Bus event → semua koneksi SSE `/events`.
    pub(crate) events: broadcast::Sender<String>,
    /// Berapa event yang PERNAH dibuang karena ada pelanggan `/events` yang tertinggal.
    /// Seumur proses, monoton. Ada supaya "ada yang hilang" berhenti jadi kejadian tak
    /// terlihat: tanpa angka ini satu-satunya jejak Lagged adalah baris log yang lewat.
    pub(crate) events_dropped: Arc<AtomicU64>,

    /// topic hex → (sender broadcast gossip, mode, generasi). Registry semua topic yang
    /// di-subscribe. `generasi` naik tiap subscribe BARU untuk topic yang sama: reader yang
    /// mati hanya boleh mencabut entri kalau generasinya masih cocok, supaya reader lama yang
    /// sekarat tak mencabut langganan yang baru saja dipasang penggantinya.
    pub(crate) topics: Arc<Mutex<HashMap<String, (GossipSender, TopicMode, u64)>>>,
    /// Pencacah generasi subscribe (monoton, seumur proses).
    pub(crate) topic_gen: Arc<AtomicU64>,
    /// topic hex → (gagang pembatal task `topic_reader`, generasi langganannya).
    ///
    /// Peta TERPISAH dari `topics` dengan sengaja. Membuang entri `topics` saja TIDAK
    /// meninggalkan topic: task reader masih memegang `GossipReceiver`, dan iroh-gossip baru
    /// benar-benar keluar saat sender DAN receiver sama-sama di-drop. Dipakai `POST /docs/forget`
    /// supaya topic yang dilupakan berhenti menerima snapshot — tanpa itu, doc yang baru
    /// dihapus akan diisi ulang oleh tetangga dalam hitungan detik. Disentuh hanya oleh
    /// `ensure_subscribed` (pasang), `reader_cleanup` (cabut), dan `forget_doc` (batalkan).
    /// Generasinya IKUT disimpan, dan itu bukan hiasan: tanpa penjagaan generasi, task
    /// `ensure_subscribed` yang lambat bisa menimpa gagang milik langganan yang LEBIH BARU,
    /// lalu menghapusnya lagi saat menyadari dirinya sudah tak berlaku — meninggalkan reader
    /// yang hidup TANPA gagang. `forget` berikutnya lalu mencabut `topics` tanpa menemukan
    /// apa pun untuk dibatalkan, dan readernya selamat memegang `GossipReceiver`.
    /// `reader_cleanup` sudah dijaga generasi sejak awal; peta ini menyamakannya.
    pub(crate) topic_readers: Arc<Mutex<HashMap<String, (tokio::task::AbortHandle, u64)>>>,
    /// Topic yang sedang/sudah dilupakan lokal — gerbang anti-kebangkitan untuk `merge_and_emit`.
    /// Isinya bertahan seumur proses: begitu boot berikutnya, ketiadaan berkas `.automerge`
    /// yang menjaga (lihat `resubscribe_docs_from_disk`).
    pub(crate) forgotten: Arc<Mutex<std::collections::HashSet<String>>>,
    /// Jatah dial catch-up yang boleh jalan BERSAMAAN di seluruh proses. Catch-up dipicu
    /// tiap subscribe, dan saat boot itu berarti puluhan topic × beberapa peer sekaligus —
    /// tanpa jatah ini, satu boot bisa melahirkan ratusan dial serentak ke kontak yang
    /// mayoritas offline, bersaing dgn contact-sync yang justru sengaja dibatasi.
    pub(crate) catch_up_slots: Arc<Semaphore>,
    /// Jatah TERPISAH untuk rantai retry colekan, diambil sebelum `catch_up_slots`. Ada supaya
    /// retry punya atapnya sendiri: tanpa ini, satu penulis yang mati di swarm 8 membuat tujuh
    /// rantai retry menahan hampir seluruh `catch_up_slots` selama ~100 detik, dan yang
    /// kelaparan justru catch-up subscribe + dorongan terarah — jaring pengaman terakhir.
    pub(crate) retry_slots: Arc<Semaphore>,

    /// Pipa doc — store CRDT-LWW opaque per-topic (lazy-load). Buta bentuk value.
    pub(crate) docs: Arc<Mutex<HashMap<String, DocStore>>>,
    pub(crate) docs_dir: PathBuf,

    /// Directory kontak (CRDT) — disync ke peer manapun via `contact-sync`.
    pub(crate) contacts: Arc<Mutex<ContactStore>>,

    /// Kontak "auto-connect" — preferensi LOKAL node ini saja, BUKAN CRDT (lihat
    /// pins.rs). Dipakai `spawn_maintenance` supaya kontak yang di-pin selalu di-sync
    /// tiap tick apa pun `updated_at`-nya/ukuran direktori.
    pub(crate) pins: Arc<Mutex<PinStore>>,

    /// Kepercayaan kontak ("trusted") — preferensi LOKAL node ini saja, BUKAN CRDT
    /// (lihat trust.rs): kalau field CRDT di ContactStore, peer manapun
    /// bisa broadcast klaim trusted lewat gossip sync biasa.
    pub(crate) trust: Arc<Mutex<TrustStore>>,

    /// Nama lokal kontak (override nickname sisi kita) — preferensi LOKAL & PRIVAT, BUKAN
    /// CRDT (lihat local_names.rs): label privat tak boleh ikut ter-broadcast ke swarm
    /// + spoofable lintas node kalau jadi field `local_name` di ContactStore.
    pub(crate) local_names: Arc<Mutex<crate::local_names::LocalNameStore>>,

    /// Bukti hidup per-kontak (liveness) — pengamatan LOKAL node ini, BUKAN CRDT (lihat
    /// liveness.rs: kalau disebar, ghost bisa dibangkitkan lewat merge & klaim "mati" jadi
    /// spoofable). Dipakai `list_contacts`/`search_contacts` untuk menyembunyikan kontak yang
    /// TERBUKTI mati, dan `spawn_maintenance` untuk memilih sasaran probe.
    /// LOCK LEAF — ambil paling akhir, jangan pegang lock lain selagi memegangnya.
    pub(crate) liveness: Arc<Mutex<crate::liveness::LivenessStore>>,
    /// Ambang penyembunyian, dibaca sekali dari env saat boot (`Copy`, tanpa Mutex).
    pub(crate) liveness_policy: crate::liveness::LivenessPolicy,

    /// Keypair X25519 (enkripsi mailbox ECDH) + pubkey hex diri sendiri.
    pub(crate) enc_secret: Arc<StaticSecret>,
    pub(crate) self_enc_pubkey: String,

    /// Path `ca.key` (keberadaannya = mesin ini "founder") + cert membership.
    pub(crate) ca_key_path: PathBuf,
    pub(crate) membership_cert_path: PathBuf,

    /// Direktori file masuk (blob transfer).
    pub(crate) incoming_dir: PathBuf,
    /// Pembukuan direktori di atas: asal (lokal/remote/warisan), waktu mendarat & sentuhan
    /// terakhir, plus kuota/TTL/LRU-nya. Hidup BERDAMPINGAN dgn `incoming_dir` — ~20 pemanggil
    /// masih memakai path mentah, dan menukar semuanya sekalian cuma akan mengaburkan diff
    /// dari perubahan yang benar-benar mengubah perilaku penghapusan.
    pub(crate) blobs: Arc<crate::blob_store::BlobStore>,
    /// Blob yang lapisan aplikasi nyatakan "jangan disapu" (artifact rilis, bukti bayar).
    /// Domain-netral: kernel tak tahu alasannya, cuma id-nya.
    pub(crate) blob_pins: crate::blob_store::BlobPinSet,
    /// Sentuhan `GET /blobs/{id}` yang belum dilipat ke sidecar. Jalur render dipanggil tiap
    /// kali browser menggambar satu foto — menulis disk di sana berarti satu tulis per render,
    /// jadi ia ditampung di memori dan dilipat sekali per tick housekeeping.
    pub(crate) blob_atime: crate::blob_store::AtimeMap,

    /// Pipa custody — titipan BYTE terenkripsi ke ≤3 kontak lain (custody.rs).
    pub(crate) custody: Arc<crate::custody::CustodyStore>,
    /// `blob_id` yang SEDANG diterima lewat jalur custody. Reservasi ini yang mencegah tiga
    /// penitip mengalirkan 64MB yang sama bersamaan (cek `incoming/{id}` saja cuma menutup
    /// kasus berurutan). `std::sync::Mutex` disengaja — dipegang O(1), TAK PERNAH melintasi
    /// `await`, dan guard `Drop`-nya tetap membersihkan saat task dibatalkan.
    pub(crate) blob_inflight: Arc<std::sync::Mutex<HashSet<String>>>,
    /// `custody_id` yang sedang dikirim/ditulis — sweep & evict wajib melewatinya.
    pub(crate) custody_inflight: Arc<std::sync::Mutex<HashSet<String>>>,
    /// Byte yang sudah DIJANJIKAN tapi belum ter-commit. Tanpa ini kuota custody bisa
    /// dilewati berlipat lewat koneksi paralel: semua stream membaca total lama yang sama,
    /// semuanya lolos, dan byte-nya baru terhitung setelah mendarat di disk.
    pub(crate) custody_reservations: Arc<std::sync::Mutex<crate::custody::CustodyReservations>>,
    /// `recipient → (next_attempt_ms, attempts)`. Rem dial storm ke penerima yang mati;
    /// tak dipersist (restart = coba lagi, wajar). LIVENESS TAK BISA dipakai untuk ini:
    /// `retain_known` memangkas entri non-kontak tiap tick, dan penerima titipan umumnya
    /// BUKAN kontak penitip.
    pub(crate) custody_backoff: Arc<Mutex<HashMap<String, (i64, u32)>>>,

    /// Pipa mailbox — titipan store-and-forward + dedupe (app,id).
    pub(crate) mailbox_outbox: Arc<MailboxOutboxStore>,
    pub(crate) mailbox_seen: Arc<Mutex<SeenSet>>,
    /// Pendaratan DURABLE sisi penerima. SSE `/events` broadcast tanpa ingatan, jadi tanpa
    /// ini titipan yang mendarat sebelum ada pelanggan hilang selamanya (dedupe menolak
    /// kiriman ulangnya). Dikuras lewat `GET /mailbox/inbox` + `POST /mailbox/ack`.
    pub(crate) mailbox_inbox: Arc<MailboxInboxStore>,

    /// Pipa feed — store append-only content-addressed fork-aware.
    pub(crate) feed_store: Arc<FeedStore>,

    /// Peer ditemukan via mDNS di LAN sama — murni UX "nearby".
    pub(crate) lan_neighbors: Arc<Mutex<HashMap<String, NeighborInfo>>>,
    /// topic hex → endpoint_id yang SEDANG jadi gossip-neighbor DI TOPIC ITU. Disimpan
    /// per-topic (bukan refcount union `HashMap<String, u32>`) supaya reader yang mati
    /// bisa membuang presence miliknya sendiri secara eksak. Dengan refcount, reader yang
    /// berhenti tanpa `NeighborDown` meninggalkan peer hantu yang tak pernah bisa
    /// didecrement — `/presence/online` lalu berbohong sampai daemon di-restart.
    /// Pembacaan "siapa saja yang online" pakai `online_peer_ids()` (union).
    pub(crate) online_peers: Arc<Mutex<HashMap<String, HashSet<String>>>>,
    /// topic hex → peer yang kita ketahui berkepentingan pada topic itu. Dua sumber, dan
    /// KEDUANYA perlu:
    /// 1. argumen `members` dari pemanggil (`POST /docs`, `/feed/subscribe`) — dipakai sisi
    ///    yang MENYUSUL (pembeli, anggota grup yang diundang);
    /// 2. `remote_id()` dari koneksi ALPN merge-sync/feed-sync yang MASUK — dipakai sisi
    ///    PENERBIT, yang subscribe ke feed-nya sendiri dgn `members` kosong (ia asalnya, tak
    ///    punya bootstrap) dan karenanya tak pernah terisi dari sumber pertama. Tanpa sumber
    ///    kedua, penjual DMarket tak punya sasaran dorongan sama sekali — offer final tak
    ///    pernah sampai walau sumber pertama sudah dipasang.
    ///
    /// Kenapa terpisah dari `online_peers`: yang di sana diisi oleh lalu lintas gossip
    /// (`NeighborUp`/pesan yang sampai). Untuk muatan yang MELEWATI batas frame gossip kita
    /// justru berhenti menyiarkan — jadi kalau dorongan terarah hanya menyasar `online_peers`,
    /// ia melaparkan sinyal yang ia sendiri butuhkan: topic yang isinya selalu kebesaran tak
    /// pernah menghasilkan lalu lintas gossip, presence-nya mengering, lalu dorongannya
    /// berhenti punya sasaran — offer katalog bisa tak pernah sampai ke pembeli walau log
    /// penjual mencatat dorongannya jalan.
    ///
    /// Sumber KETIGA: penulis yang colekannya kita tarik lewat sentinel.
    /// Itu memang MELEBARKAN paparan dial — `f` di sentinel bisa peer yang belum pernah kita
    /// dial untuk topic ini. Yang menahannya: pemanggil hanya memproses sentinel dari peer yang
    /// sudah dikenal (kontak/anggota/tetangga online), dan kedua sisi ALPN tetap memeriksa
    /// langganan sendiri (`subscribed_as`).
    ///
    /// Nilainya `peer → TopicMember`, bukan sekadar himpunan: `resync_topic` memilih 8
    /// sasaran, dan dgn `HashSet` urutannya tak punya arti apa pun — begitu sentinel
    /// menumbuhkan daftar ini di swarm besar, sasaran dorongan berubah jadi undian. Yang
    /// terbaru didahulukan, daftarnya dipangkas di `TOPIC_MEMBERS_CAP`, dan `tepercaya`
    /// memisahkan "aplikasi sendiri yang menyebutkan peer ini" dari "peer ini mendaftarkan
    /// dirinya lewat kabel" (lihat `MemberSource`).
    pub(crate) topic_members: Arc<Mutex<HashMap<String, HashMap<String, TopicMember>>>>,
    /// Pembukuan colekan gossip (dedupe generasi, debounce tarik, rem siar). Lihat
    /// `sentinel.rs`.
    pub(crate) sentinel: Arc<Mutex<crate::sentinel::SentinelState>>,
    /// endpoint_id → kapan TERAKHIR peer itu terbukti hidup (`NeighborUp` atau pesan gossip
    /// yang benar-benar sampai). Terpisah dari `online_peers` karena yang di sana cuma
    /// keanggotaan biner: begitu peer masuk, bukti-bukti berikutnya tak meninggalkan jejak
    /// apa pun. Penyapu hantu (`reap_ghost_presence`) butuh jejak itu supaya tak menjatuhkan
    /// vonis berdasarkan snapshot yang sudah didahului bukti lebih baru.
    pub(crate) presence_seen: Arc<Mutex<HashMap<String, i64>>>,

    /// Status koneksi keep-alive tiap kontak auto-connect (pin) — endpoint_id → PinLink.
    /// Diisi `spawn_pin_keepalive`, dibaca `GET /pins/status`. Auto-connect NYATA: koneksi
    /// iroh ditahan hidup, bukan cuma metadata ke-refresh (WS-C).
    pub(crate) pinned_links: Arc<Mutex<HashMap<String, crate::state::PinLink>>>,

    /// Nonce QR trust-binding (nonce hex → expiry_ms) — in-memory murni, TIDAK
    /// dipersist (ephemeral, hilang saat restart wajar & aman). Lihat trust.rs.
    pub(crate) qr_nonces: Arc<Mutex<HashMap<String, i64>>>,

    /// Kunci enkripsi simetris per-topic doc (topic hex → daftar 32-byte, TERBARU DI DEPAN).
    /// Diisi `POST /docs/key` (1:1 = derive ECDH dari enc_pubkey peer; grup = kunci acak dari
    /// pemanggil). Value doc di topic ber-kunci di-enkripsi ChaCha20 sebelum simpan+broadcast,
    /// didekripsi sebelum emit/serve — isi chat tak lagi plaintext di gossip. In-memory (di-set
    /// ulang FE saat buka percakapan). Kernel tetap buta arti value; cuma tahu "topik ini
    /// terenkripsi".
    ///
    /// **Kenapa DAFTAR, bukan satu kunci.** Grup DChat merotasi kunci saat anggota dikeluarkan,
    /// sementara doc CRDT-nya menyimpan riwayat apa adanya — pesan lama tetap terenkripsi
    /// dengan kunci lama selamanya. Satu kunci berarti tiap rotasi menghapus keterbacaan
    /// seluruh percakapan sebelumnya untuk SEMUA anggota; itu harga yang tak sebanding dengan
    /// mengeluarkan satu orang.
    pub(crate) topic_keys: Arc<Mutex<HashMap<String, Vec<[u8; 32]>>>>,

    /// Pipa stream — terowongan byte berpagar (`streams.json`). Confignya dimuat SEKALI
    /// saat boot: mengubahnya saat koneksi hidup berarti pagar yang berlaku untuk sebuah
    /// sambungan berbeda dari pagar yang tertulis, dan tak ada yang bisa melihat selisihnya.
    pub(crate) streams: Arc<crate::stream::StreamState>,
}

impl TopicMode {
    /// Label stabil untuk `GET /topics` — dipakai manusia & skrip uji, jangan diubah.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            TopicMode::Ephemeral => "ephemeral",
            TopicMode::MergeDoc => "merge_doc",
            TopicMode::AppendFeed => "append_feed",
        }
    }
}

/// Berapa kunci per topik yang disimpan. Batas ini BUKAN sekadar penjaga memori: kunci yang
/// terbuang di sini adalah kunci yang membuka pesan lama, jadi melewatinya berarti riwayat
/// sebelum rotasi ke-N berubah jadi deretan `dlenc1:` di layar SEMUA anggota — persis kerusakan
/// yang mekanisme daftar-kunci ini dibangun untuk mencegah. Batas yang terlalu ketat langsung
/// terasa: dengan batas 8, rotasi ke-9 mengunci tiga pesan pertama untuk selamanya.
///
/// Karena itu angkanya dipilih longgar (64 rotasi keanggotaan dalam satu grup — jauh di atas
/// pemakaian nyata) dan WAJIB ≥ batas riwayat kunci di frontend (`lib/groups.js::setKeys`).
/// Kalau frontend menyimpan lebih banyak dari yang bisa dipegang kernel, kunci kelebihan itu
/// tetap tersimpan di localStorage tapi tak pernah bisa dipakai — hilang diam-diam.
/// 64 × 32 byte = 2 KB per topik; memorinya tak layak dikhawatirkan.
const MAX_TOPIC_KEYS: usize = 64;

/// Sisipkan `key` sbg yang terbaru, buang duplikat, potong yang paling lama. Dipisah dari
/// `Node` supaya bisa diuji tanpa menyalakan endpoint iroh.
fn push_topic_key(keys: &mut Vec<[u8; 32]>, key: [u8; 32]) {
    keys.retain(|k| k != &key);
    keys.insert(0, key);
    keys.truncate(MAX_TOPIC_KEYS);
}

#[cfg(test)]
mod topic_key_tests {
    use super::{push_topic_key, MAX_TOPIC_KEYS};

    fn k(n: u8) -> [u8; 32] {
        [n; 32]
    }

    #[test]
    fn kunci_terbaru_di_depan_dan_tak_digandakan() {
        let mut keys = Vec::new();
        push_topic_key(&mut keys, k(1));
        push_topic_key(&mut keys, k(2));
        push_topic_key(&mut keys, k(1)); // frontend mendaftar ulang riwayat tiap buka percakapan
        assert_eq!(keys, vec![k(1), k(2)], "dedup + pindah ke depan, bukan menggelembung");
    }

    /// Yang dibuang saat penuh WAJIB yang paling lama: frontend mendaftarkan riwayat urut
    /// lama → baru, jadi memotong dari ujung yang salah berarti membuang justru kunci yang
    /// sedang dipakai mengenkripsi.
    #[test]
    fn melewati_batas_membuang_yang_paling_lama() {
        let mut keys = Vec::new();
        for n in 0..(MAX_TOPIC_KEYS as u8 + 5) {
            push_topic_key(&mut keys, k(n));
        }
        assert_eq!(keys.len(), MAX_TOPIC_KEYS);
        assert_eq!(keys[0], k(MAX_TOPIC_KEYS as u8 + 4), "terbaru tetap di depan");
        assert_eq!(keys[MAX_TOPIC_KEYS - 1], k(5), "lima kunci tertua yang terbuang");
    }
}

impl Node {
    /// Kunci topik ini, terbaru di depan. Kosong = topik tak terenkripsi.
    pub(crate) async fn keys_for_topic(&self, topic: &str) -> Vec<[u8; 32]> {
        self.topic_keys
            .lock()
            .await
            .get(topic)
            .cloned()
            .unwrap_or_default()
    }

    /// Catat kunci sebagai yang TERBARU untuk topik ini. Idempoten: kunci yang sudah dikenal
    /// dipindahkan ke depan alih-alih digandakan — frontend mendaftarkan ulang seluruh riwayat
    /// kunci tiap kali membuka percakapan, jadi tanpa dedup daftarnya akan menggelembung oleh
    /// isi yang sama.
    pub(crate) async fn remember_topic_key(&self, topic: &str, key: [u8; 32]) {
        let mut map = self.topic_keys.lock().await;
        push_topic_key(map.entry(topic.to_string()).or_default(), key);
    }

    /// Union endpoint_id yang online di topic MANA PUN. Semua pembaca presence pakai ini —
    /// bentuk per-topik `online_peers` itu urusan internal fabric. `BTreeSet` supaya
    /// urutannya stabil (output `/presence/online` tak berubah-ubah antar panggilan).
    pub(crate) async fn online_peer_ids(&self) -> Vec<String> {
        self.online_peers
            .lock()
            .await
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// `true` kalau `peer` masih online lewat topic selain `except_topic`. Dipakai
    /// presence_down/cleanup reader supaya SSE `offline` cuma dikirim saat peer benar-benar
    /// hilang dari union (perilaku yang sama dgn refcount lama, jangan sampai regresi).
    pub(crate) async fn peer_online_elsewhere(&self, except_topic: &str, peer: &str) -> bool {
        self.online_peers
            .lock()
            .await
            .iter()
            .any(|(t, peers)| t != except_topic && peers.contains(peer))
    }
}
