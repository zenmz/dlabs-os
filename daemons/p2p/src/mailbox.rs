//! Pipa `mailbox` — 1:1 opaque terenkripsi (ECDH X25519 + ChaCha20 + sig ed25519),
//! at-least-once, dedupe `(app,id)`, store-and-forward via swarm. Kernel TAK PERNAH
//! tahu arti `app`/`msg_type`/`payload` (semua di dalam ciphertext). Konfirmasi kirim
//! = event SSE `delivered` saat dial langsung sukses.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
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

/// Plafon baca amplop. 2 MiB, bukan 512 KB: `MAX_PAYLOAD_BYTES` 400 KB bisa membengkak di
/// dua tempat sebelum sampai ke kabel — escaping JSON di dalam plaintext, lalu pembungkus
/// base64 di luar. Plafon lama membuat separuh atas rentang yang diiklankan mustahil dipakai.
const MAX_MAILBOX_ENVELOPE: usize = 2 * 1024 * 1024;
const MAX_PAYLOAD_BYTES: usize = 400 * 1024;
const MAX_PER_SENDER_RECIPIENT: usize = 50;
const MAX_TOTAL_DISK_BYTES: u64 = 50 * 1024 * 1024;
const MAX_TTL_SECS: u64 = 7 * 24 * 3600;
const MAX_PROXIES_PER_MESSAGE: usize = 3;
const MAX_SEEN_ENTRIES: usize = 4096;
/// Plafon inbox penerima. Titipan yang tak muat DITOLAK (pengirim menahan outbox-nya dan
/// mencoba lagi), bukan menggusur yang lama — lihat `has_room`.
const DEFAULT_MAX_INBOX_DISK_BYTES: u64 = 50 * 1024 * 1024;
/// Jatah satu pengirim di inbox kita. Tanpa ini satu peer bisa memenuhi seluruh inbox dan
/// membuat titipan orang lain ditolak; dengan ini paparannya tinggal sepersepuluh.
const DEFAULT_MAX_INBOX_PER_SENDER_BYTES: u64 = 5 * 1024 * 1024;

/// Kedua plafon bisa diturunkan lewat env — SATU-SATUNYA cara harness bisa menyentuh jalur
/// penolakan tanpa mengirim puluhan megabyte (dan amplop mailbox sendiri berhenti di 512KB,
/// jadi "kirim yang besar-besar" bukan tuas yang tersedia). Pola sama `P2P_BLOB_MAX_BYTES`.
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

/// Wire di kabel (direct & relay identik — proxy sekadar meneruskan blob opaque).
///
/// # Kenapa ciphertext punya DUA bentuk
///
/// `Vec<u8>` diserialisasi serde_json jadi ARRAY ANGKA (`[122,122,…]`) — sekitar 4 byte kabel
/// per byte muatan. Dengan `MAX_MAILBOX_ENVELOPE` lama 512 KB, itu berarti payload di atas
/// ~120 KB **tak pernah bisa mendarat**: penerima gagal `read_to_end`, koneksi ditutup tanpa
/// balasan, pengirim menyangka dial gagal lalu menitipkannya ke proxy, dan proxy menolaknya
/// dengan alasan yang sama. Senyap total — padahal `MAX_PAYLOAD_BYTES` mengiklankan 400 KB,
/// dan pada muatan seukuran itu kirimannya konsisten NOL mendarat.
///
/// Perbaikannya menghindari memutus peer versi lama: muatan kecil TETAP memakai `ciphertext`
/// (wire lama, apa adanya), dan hanya muatan besar — yang pada peer lama memang sudah pasti
/// gagal — memakai `c64` (base64, ~1,34× bukan ~4×). Peer lama yang menerima bentuk `c64`
/// membaca `ciphertext` kosong (`serde(default)`) lalu menolaknya di verifikasi tanda tangan:
/// gagal bersih, bukan korupsi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MailboxWire {
    pub(crate) recipient: String,
    /// `{sender}:{app}:{id}` — identitas titipan (nama file outbox).
    pub(crate) msg_id: String,
    pub(crate) sender: String,
    pub(crate) sender_enc_pubkey: String,
    #[serde(default)]
    pub(crate) ciphertext: Vec<u8>,
    /// Ciphertext base64 — dipakai HANYA untuk muatan besar. Absen pada pesan biasa supaya
    /// wire-nya identik dengan versi lama.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) c64: Option<String>,
    pub(crate) nonce: Vec<u8>,
    pub(crate) signature: String,
    pub(crate) ttl_secs: u64,
}

/// Di atas ini, ciphertext dikirim base64. Ambangnya dipilih supaya bentuk lama tetap dipakai
/// selama ia masih muat di plafon amplop LAMA (512 KB ÷ ~4) — jadi satu-satunya pesan yang
/// memakai bentuk baru adalah pesan yang pada peer lama toh tak akan pernah mendarat.
const CIPHERTEXT_B64_THRESHOLD: usize = 100 * 1024;

impl MailboxWire {
    /// Ciphertext apa pun bentuknya di kabel. `None` = amplop tak berbentuk (dua-duanya
    /// kosong, atau base64 rusak).
    pub(crate) fn ciphertext_bytes(&self) -> Option<Vec<u8>> {
        match &self.c64 {
            Some(s) => b64_decode(s),
            None if !self.ciphertext.is_empty() => Some(self.ciphertext.clone()),
            None => None,
        }
    }

    /// Pilih bentuk kabel sesuai ukuran. Dipanggil SEKALI saat menyusun amplop.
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

/// Plaintext (DI DALAM ciphertext) — `app`/`msg_type`/`id`/`payload` opaque bagi kernel;
/// proxy relay pun tak tahu app apa yang lewat.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MailboxPlaintext {
    app: String,
    msg_type: String,
    id: String,
    payload: String,
}

/// Tanda tangan menutup ciphertext MENTAH, bukan bentuk kabelnya — jadi ia identik untuk
/// bentuk lama maupun base64, dan mengubah pembungkusnya tak pernah bisa memalsukan apa pun.
fn signing_bytes(w: &MailboxWire, ciphertext: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(ciphertext.len() + w.nonce.len() + 128);
    v.extend_from_slice(w.recipient.as_bytes());
    v.push(0);
    v.extend_from_slice(w.msg_id.as_bytes());
    v.push(0);
    // enc_pubkey pengirim ikut ditandatangani → tak bisa ditukar MITM di kabel.
    v.extend_from_slice(w.sender_enc_pubkey.as_bytes());
    v.push(0);
    v.extend_from_slice(ciphertext);
    v.push(0);
    v.extend_from_slice(&w.nonce);
    v.extend_from_slice(&w.ttl_secs.to_le_bytes());
    v
}

/// `Some(ciphertext)` kalau tanda tangannya sah. Mengembalikan byte-nya sekalian supaya
/// pemanggil tak perlu men-decode base64 dua kali.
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

// --- dedupe (app,id) FIFO in-memory -----------------------------------------

#[derive(Default)]
pub(crate) struct SeenSet {
    seen: HashSet<(String, String)>,
    order: VecDeque<(String, String)>,
    /// Path persist (WS-E-P1.3). None = in-memory murni (dipakai test). Dipersist supaya
    /// dedupe (app,id) TAK reset saat daemon restart → pesan lama tak bisa di-replay.
    path: Option<PathBuf>,
}

impl SeenSet {
    /// Muat dari disk (kalau ada) + set path persist. FIFO cap tetap `MAX_SEEN_ENTRIES`.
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

    /// Baca tanpa menandai — dipakai `handle_final_delivery` supaya penandaan bisa ditunda
    /// sampai byte-nya benar-benar mendarat di disk.
    fn contains(&self, app: &str, id: &str) -> bool {
        self.seen.contains(&(app.to_string(), id.to_string()))
    }
}

// --- store-and-forward (LOCAL-ONLY outbox) ----------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MailboxEntry {
    wire: MailboxWire,
    received_at: i64,
    expires_at: i64,
}

pub(crate) struct MailboxOutboxStore {
    dir: PathBuf,
}

impl MailboxOutboxStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("buat dir mailbox {dir:?}"))?;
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
        let path = self.path_for(&env.wire.msg_id).context("msg_id tak valid")?;
        atomic_write(&path, &serde_json::to_vec_pretty(env)?).context("tulis mailbox envelope")?;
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

    fn all(&self) -> Vec<MailboxEntry> {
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

// --- inbox durable sisi PENERIMA --------------------------------------------

/// Titipan yang SUDAH didekripsi & menunggu diambil lapisan aplikasi.
///
/// Ada karena SSE `/events` adalah bus broadcast tanpa ingatan: pesan yang mendarat saat
/// tak ada pelanggan (jendela boot `boot.rs`, atau `p2p:listen` yang memang proses OS
/// terpisah dan bisa belum tersambung berdetik-detik) dipancarkan ke NOL pendengar, tapi
/// `SeenSet` terlanjur menandainya terlihat dan pengirim terlanjur diberi `ok:true` —
/// pengiriman ulang lalu ditolak sebagai duplikat, dan pesannya hilang bagi aplikasi.
/// Polanya menyalin custody (`custody.rs`): byte mendarat DURABLE dulu, `emit()` cuma
/// pemberitahuan. Plaintext yang disimpan, bukan wire — pengurasan tak perlu mengulang
/// derive+decrypt, dan wire-nya toh cuma amplop transport.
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
        std::fs::create_dir_all(&dir).with_context(|| format!("buat dir mailbox inbox {dir:?}"))?;
        Ok(Self { dir })
    }

    /// Nama file = `{16 hex pertama sender}-{sha256(app\0id)}.json`.
    ///
    /// Bagian hash: `app`/`id` datang dari plaintext pengirim, jadi tak boleh menyentuh path
    /// apa adanya (`../`, `/`, nama sepanjang 400KB) — hash menutup semuanya sekaligus, dan
    /// identitas aslinya tetap utuh di dalam JSON. Prefiks pengirim ada supaya kuota
    /// per-pengirim bisa dihitung dari METADATA saja (`read_dir` + `len()`), tanpa membaca
    /// dan mem-parse seluruh direktori pada tiap titipan masuk.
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

    /// Berkas milik `(app,id)` ini, pengirim mana pun. Ack cuma tahu `(app,id)`, dan itu
    /// memang kuncinya — prefiks pengirim hanya alat pembukuan kuota.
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

    /// Titipan pertama yang mendarat MENANG — tulisan berikutnya untuk `(app,id)` sama tidak
    /// menimpanya. `SeenSet` cuma memuat 4096 entri terakhir, jadi sesudah entri itu
    /// tergulung keluar, pengirim LAIN bisa mengirim `(app,id)` yang sama; tanpa penjagaan
    /// ini isi titipan sah yang belum diambil bisa diganti diam-diam.
    pub(crate) fn insert(&self, entry: &MailboxInboxEntry) -> Result<()> {
        if self.find_by_key(&entry.app, &entry.id).is_some() {
            return Ok(());
        }
        let path = self.path_for(&entry.sender, &entry.app, &entry.id);
        atomic_write(&path, &serde_json::to_vec_pretty(entry)?).context("tulis mailbox inbox")?;
        Ok(())
    }

    pub(crate) fn remove(&self, app: &str, id: &str) -> bool {
        self.find_by_key(app, id)
            .is_some_and(|p| std::fs::remove_file(p).is_ok())
    }

    /// Byte terpakai — METADATA saja, dan hanya berkas `.json` (sisa `.tmp` dari `atomic_write`
    /// yang mati di tengah jalan tidak boleh ikut memakan jatah orang).
    fn bytes_used(&self, sender_prefix: Option<&str>) -> u64 {
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let Some(nama) = e.file_name().to_str().map(str::to_string) else {
                    return false;
                };
                nama.ends_with(".json") && sender_prefix.is_none_or(|p| nama.starts_with(p))
            })
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    /// `true` kalau titipan sebesar `ukuran` dari `sender` masih muat.
    ///
    /// Titipan yang tak muat DITOLAK, bukan menggusur yang lama — kalau ia menggusur, siapa
    /// pun yang bisa menjangkau kita bisa membuang order/bundle lisensi sah yang belum
    /// diambil hanya dengan mengirim sampah, dan kehilangannya permanen (dedupe menolak
    /// kiriman ulang yang sah). Ditolak = pengirim menahan outbox-nya dan mencoba lagi.
    /// Jatah per-pengirim membatasi seberapa besar bagian inbox yang bisa dikuasai satu peer.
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

    /// Daftar tertunda, TERTUA DULU — lapisan aplikasi memutar ulang dalam urutan datang.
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

    /// Metadata saja — `GET /mailbox/status` tak perlu mem-parse seluruh direktori.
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

    /// Buang yang kedaluwarsa, plus `.tmp` yatim dari `atomic_write` yang mati di tengah
    /// jalan (tanpa ini sisa itu duduk di direktori selamanya).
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

// --- penerimaan akhir (dua ALPN) — TIDAK PERNAH cabang by app ----------------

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

    // URUTANNYA PENTING: baca dedupe (tanpa menandai) → mendarat durable → baru tandai.
    // Kalau penandaan dipersist lebih dulu lalu proses mati sebelum berkas inbox ditulis,
    // sesudah restart pesannya tak ada di mana-mana DAN kiriman ulang pengirim dijawab
    // "duplikat" — persis kehilangan yang inbox ini dibangun untuk menutup.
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
    // Ditolak, BUKAN menggusur yang lama: kalau inbox penuh menggusur, siapa pun yang bisa
    // menjangkau kita bisa membuang titipan sah yang belum diambil hanya dengan mengirim
    // sampah — dan kehilangannya permanen, karena dedupe menolak kiriman ulang yang sah.
    let ukuran = (plain.payload.len() + plain.app.len() + plain.id.len() + 256) as u64;
    if !node.mailbox_inbox.has_room(&wire.sender, ukuran) {
        warn!(app = %plain.app, sender = %wire.sender, "mailbox: inbox penuh, titipan ditolak (pengirim akan coba lagi)");
        return reject("inbox penerima penuh");
    }
    if let Err(e) = node.mailbox_inbox.insert(&entry) {
        // Gagal mendarat = jangan mengaku sukses. `SeenSet` belum ditandai, jadi kiriman
        // ulang pengirim punya jalan masuk tanpa perlu melonggarkan dedupe.
        warn!(app = %plain.app, id = %plain.id, error = %e, "mailbox: gagal simpan inbox, titipan ditolak");
        return reject("gagal simpan titipan di penerima");
    }
    // Baru sekarang sah menandai: byte-nya sudah ada di disk.
    if !node
        .mailbox_seen
        .lock()
        .await
        .insert_if_new(&plain.app, &plain.id)
    {
        // Koneksi lain (direct vs relay) menang balapan di jendela antara `contains` dan
        // sini. Berkasnya satu — `insert` tak menimpa — jadi cukup diam-diam ok, tanpa emit
        // kedua.
        return accept_ok();
    }

    // `sender` ikut dipancarkan karena ia BUKTI, bukan klaim: `verify_signature` di atas
    // memverifikasi tanda tangan TERHADAP `wire.sender` sebagai public key, dan jalur
    // proxy menolak `from != wire.sender`. Tanpa field ini konsumen yang perlu tahu
    // siapa pengirimnya hanya punya nilai yang ditulis pengirim sendiri di dalam
    // payload — bisa diisi apa saja oleh kontak dikenal mana pun. Tetap domain-blind:
    // kernel tak tahu siapa memakainya untuk apa.
    emit(
        &node.events,
        json!({ "type": "mailbox", "app": plain.app, "msg_type": plain.msg_type, "id": plain.id, "payload": plain.payload, "sender": wire.sender }),
    );
    info!(app = %plain.app, id = %plain.id, "mailbox: diterima & diteruskan ke plugin");
    accept_ok()
}

/// Sisi PROXY relay — sender wajib kontak dikenal proxy (gerbang trust generik).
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
    info!(msg_id, sender, recipient, "mailbox: titipan diterima (proxy)");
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
        // Bukti hidup inbound (kanal QUIC terautentikasi) — lihat liveness.rs.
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

// --- kirim ------------------------------------------------------------------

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
        warn!(msg_id = %wire.msg_id, "mailbox: tak ada proxy berhasil (semua offline/tolak)");
    }
}

/// Siapkan titipan 1:1 dan SIMPAN ke outbox sebelum satu byte pun dikirim. Mengembalikan
/// entri yang sudah durable; pengantarannya urusan `deliver_mailbox`.
async fn siapkan_titipan(
    node: &Node,
    recipient: &str,
    app: &str,
    msg_type: &str,
    id: &str,
    payload: &str,
) -> Result<MailboxEntry, String> {
    let recipient_enc_pubkey = node.contacts.lock().await.enc_pubkey_of(recipient);
    let Some(recipient_enc_pubkey) = recipient_enc_pubkey else {
        return Err("recipient belum dikenal (belum sync sbg kontak / tanpa enc_pubkey)".into());
    };
    let Some(shared) = derive_shared_key(&node.enc_secret, &recipient_enc_pubkey) else {
        return Err("recipient enc_pubkey tak valid".into());
    };

    let plain = MailboxPlaintext {
        app: app.to_string(),
        msg_type: msg_type.to_string(),
        id: id.to_string(),
        payload: payload.to_string(),
    };
    let plain_bytes = serde_json::to_vec(&plain).map_err(|e| format!("serialize payload: {e}"))?;
    let (ciphertext, nonce) = encrypt(&shared, &plain_bytes);

    // `app` WAJIB di msg_id — dedupe granularitas (app,id); tanpa app dua app beda dgn
    // id sama saling menimpa file outbox.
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
    // Bentuk kabelnya dipilih di sini (array apa adanya vs base64), tapi yang ditandatangani
    // selalu byte MENTAH — jadi tanda tangannya identik untuk kedua bentuk.
    let sig = node
        .endpoint
        .secret_key()
        .sign(&signing_bytes(&wire, &ciphertext));
    wire.signature = to_hex(&sig.to_bytes());
    wire.set_ciphertext(ciphertext);

    // DURABEL DULU, BARU CEPAT. Urutan ini bukan detail kosmetik: kalau outbox baru
    // ditulis SESUDAH dial langsung menyerah (DIRECT_DIAL_TIMEOUT, 4 detik), sementara
    // `POST /mailbox/send` sudah menjawab `{"ok":true}` sejak detik nol, selama empat detik
    // itu pesannya tak ada di mana pun kecuali RAM — dan pengirim yang menutup app di dalam
    // jendela itu kehilangan pesannya tanpa satu pun tanda: tak ada galat, tak ada centang
    // yang berubah, dan kehilangannya PERMANEN (SIGKILL sesudah send → outbox count=0
    // sesudah boot, pesan tak pernah mendarat).
    //
    // Ongkosnya jujur: kini SETIAP kiriman 1:1 menulis satu berkas ke disk, termasuk yang
    // akan sukses seketika (lalu berkas itu dihapus lagi). Itu ditukar dengan sifat yang tak
    // bisa didapat dengan cara lain — begitu pemanggil diberi tahu "diterima", kiriman itu
    // sudah ada di disk.
    let ttl = wire.ttl_secs.min(MAX_TTL_SECS);
    let now = now_ms();
    let entry = MailboxEntry {
        wire: wire.clone(),
        received_at: now,
        expires_at: now + (ttl as i64) * 1000,
    };
    node.mailbox_outbox
        .insert(&entry)
        .map_err(|e| format!("gagal simpan outbox lokal: {e}"))?;
    Ok(entry)
}

/// Antar titipan yang SUDAH durable di outbox: coba dial langsung dulu, kalau gagal titipkan
/// ke swarm. Dipanggil di background — kegagalan di sini tak menghilangkan apa pun, karena
/// entri-nya masih di outbox dan tick maintenance akan mencoba lagi.
async fn deliver_mailbox(node: &Node, entry: MailboxEntry, app: &str, id: &str) {
    let wire = entry.wire;
    let Ok(payload_bytes) = serde_json::to_vec(&wire) else {
        warn!(id, "mailbox: gagal serialisasi wire saat mengantar");
        return;
    };

    if let Ok(peer) = wire.recipient.parse::<EndpointId>() {
        if send_envelope_await_ok(&node.endpoint, peer, MAILBOX_ALPN, &payload_bytes, Some(DIRECT_DIAL_TIMEOUT)).await {
            info!(id, recipient = %wire.recipient, "mailbox: terkirim langsung");
            // Baru boleh dihapus SESUDAH lawan mengaku menerima (`await_ok`), bukan sesudah
            // byte-nya ditulis ke kabel.
            node.mailbox_outbox.remove(&wire.msg_id);
            emit(&node.events, json!({ "type": "delivered", "topic": format!("mailbox:{app}:{id}") }));
            return;
        }
    }

    // Dial gagal/timeout — entri tetap di outbox utk retry, plus dititipkan ke swarm.
    store_via_swarm(node, &wire).await;
}

// --- HTTP -------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct MailboxSendReq {
    recipient: String,
    app: String,
    #[serde(rename = "type")]
    msg_type: String,
    id: String,
    payload: String,
}

/// `POST /mailbox/send` — titipan disimpan durable DULU (ditunggu), pengantarannya
/// baru di-spawn. `persisted` di jawaban membedakan "sudah di disk" dari "cuma diterima".
pub(crate) async fn mailbox_send(
    State(node): State<Node>,
    Json(req): Json<MailboxSendReq>,
) -> impl IntoResponse {
    if decode_hex32(&req.recipient).is_none() {
        return bad_request("recipient bukan endpoint_id valid");
    }
    if req.app.is_empty() || req.id.is_empty() {
        return bad_request("app dan id wajib");
    }
    if req.payload.len() > MAX_PAYLOAD_BYTES {
        return bad_request("payload terlalu besar utk mailbox");
    }
    // Penyimpanan DITUNGGU; pengantarannya yang di-spawn. Kalau seluruhnya di-spawn dan
    // `ok:true` dijawab sebelum apa pun menyentuh disk, pengirim yang app-nya tertutup dalam
    // empat detik berikutnya kehilangan pesannya diam-diam.
    let entry = match siapkan_titipan(&node, &req.recipient, &req.app, &req.msg_type, &req.id, &req.payload).await {
        Ok(entry) => entry,
        Err(e) => {
            // Kontrak jawaban SENGAJA tak diubah jadi 4xx di sini: `mailboxSend()` di Laravel
            // memakai `->throw()`, jadi menjadikannya galat akan meledak di jalur DMarket/DAgent
            // yang selama ini menganggapnya no-op. Yang diperbaiki hari ini kehilangan data;
            // kejujuran jawaban untuk "recipient belum punya enc_pubkey" dicatat terpisah di
            // plugins/DChat/docs/ sebagai keputusan yang masih terbuka.
            warn!(app = %req.app, id = %req.id, error = %e, "mailbox: gagal siapkan titipan");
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

/// Batas satu tarikan `GET /mailbox/inbox`. Sengaja kecil: pengurasan memutar ulang tiap
/// entri lewat jalur event Laravel, dan sisanya toh terambil di tarikan berikutnya.
const INBOX_LIST_DEFAULT: usize = 100;
const INBOX_LIST_MAX: usize = 500;

#[derive(Deserialize)]
pub(crate) struct InboxQuery {
    app: Option<String>,
    limit: Option<usize>,
}

/// `GET /mailbox/inbox` — titipan yang sudah mendarat tapi belum diakui lapisan aplikasi.
/// Membaca saja; entri baru hilang sesudah `POST /mailbox/ack`.
pub(crate) async fn mailbox_inbox_list(
    State(node): State<Node>,
    axum::extract::Query(q): axum::extract::Query<InboxQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(INBOX_LIST_DEFAULT).clamp(1, INBOX_LIST_MAX);
    let items = node.mailbox_inbox.list(q.app.as_deref(), limit);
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
    /// Bentuk jamak — satu ronde pengurasan mengakui banyak entri sekaligus.
    #[serde(default)]
    items: Vec<InboxAckItem>,
}

/// `POST /mailbox/ack` — lapisan aplikasi sudah memproses titipan, buang dari inbox.
/// TIDAK menyentuh `SeenSet`: dedupe `(app,id)` tetap berlaku seumur hidupnya sendiri,
/// jadi ack bukan pintu belakang untuk memutar ulang pesan lama.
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

/// Coba teruskan SATU titipan ke `recipient` (dipanggil task periodic) — sukses → hapus.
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
        // Emit `delivered` HANYA kalau ini outbox milik kita sendiri (pengirim asli) —
        // supaya status pesan yang tadinya "queued" naik jadi terkirim saat retry berhasil.
        // Di node PROXY (`wire.sender != self`) titipan orang lain: jangan emit (bukan
        // pesan kita; DChat lokal tak menunggu topic itu). msg_id = `{sender}:{app}:{id}`.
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
        assert!(!seen.insert_if_new("dmarket", "order-1"), "app+id sama = duplikat");
        assert!(seen.insert_if_new("dwallet", "order-1"), "app beda bukan duplikat");
    }

    /// Rakit amplop lengkap persis seperti `send_mailbox`, dgn payload sepanjang `payload_len`.
    fn amplop_uji(payload_len: usize) -> (MailboxWire, StaticSecret) {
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
        let (mut wire, recipient_enc) = amplop_uji(13);
        assert!(wire.c64.is_none(), "muatan kecil tetap memakai wire lama");
        assert!(verify_signature(&wire).is_some(), "sig valid harus lolos");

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
            "tamper ciphertext harus patahkan sig"
        );
    }

    /// `MAX_PAYLOAD_BYTES` mengiklankan 400 KB, tapi `Vec<u8>` jadi ARRAY
    /// ANGKA di JSON (~4 byte kabel per byte muatan) sehingga amplopnya menabrak plafon baca
    /// dan payload di atas ~120 KB tak pernah mendarat — senyap, karena penerima menutup
    /// koneksi tanpa balasan dan pengirim menyangka dial gagal.
    #[test]
    fn payload_terbesar_yang_diiklankan_muat_di_kabel() {
        let (wire, recipient_enc) = amplop_uji(MAX_PAYLOAD_BYTES);
        assert!(wire.c64.is_some(), "muatan besar wajib pakai bentuk base64");
        assert!(wire.ciphertext.is_empty(), "jangan kirim dua-duanya");

        let amplop = serde_json::to_vec(&wire).unwrap();
        assert!(
            amplop.len() <= MAX_MAILBOX_ENVELOPE,
            "amplop {} byte melewati plafon baca {} byte — payload terbesar yang diiklankan \
             tak akan pernah mendarat",
            amplop.len(),
            MAX_MAILBOX_ENVELOPE
        );

        // Dan ia benar-benar bisa dibaca ulang di sisi penerima, apa adanya.
        let masuk: MailboxWire = serde_json::from_slice(&amplop).unwrap();
        let ciphertext = verify_signature(&masuk).expect("sig valid melintasi bentuk base64");
        let shared_recv = derive_shared_key(&recipient_enc, &masuk.sender_enc_pubkey).unwrap();
        let back: MailboxPlaintext =
            serde_json::from_slice(&decrypt(&shared_recv, &ciphertext, &masuk.nonce).unwrap())
                .unwrap();
        assert_eq!(back.payload.len(), MAX_PAYLOAD_BYTES);
    }

    /// Bentuk lama harus tetap dipakai untuk muatan biasa — kalau tidak, SEMUA pesan (termasuk
    /// chat sehari-hari) berhenti bisa dibaca peer versi lama, dan itu regresi yang jauh lebih
    /// besar daripada cacat yang sedang diperbaiki.
    #[test]
    fn muatan_biasa_tetap_berbentuk_wire_lama() {
        for n in [0usize, 1024, CIPHERTEXT_B64_THRESHOLD - 4096] {
            let (wire, _) = amplop_uji(n);
            let json = serde_json::to_string(&wire).unwrap();
            assert!(wire.c64.is_none(), "payload {n} byte tak boleh pindah bentuk");
            assert!(!json.contains("\"c64\""), "field baru tak boleh muncul di kabel");
        }
    }

    /// Peer lama yang menerima bentuk base64 membaca `ciphertext` kosong. Yang penting: ia
    /// menolaknya dgn BERSIH (tanda tangan tak sah), bukan memprosesnya separuh jalan.
    #[test]
    fn amplop_tanpa_ciphertext_ditolak_bersih() {
        let (wire, _) = amplop_uji(MAX_PAYLOAD_BYTES);
        let mut lama = wire.clone();
        lama.c64 = None; // persis yang dilihat peer versi lama
        assert!(lama.ciphertext_bytes().is_none());
        assert!(verify_signature(&lama).is_none());

        // base64 rusak juga ditolak, bukan panik.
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
    fn outbox_menerima_msg_id_berisi_titik_dua_dan_backslash() {
        let dir = tmp_dir("outbox-nama");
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
    fn outbox_entri_bernama_lama_tetap_terbaca_dan_terhapus() {
        let dir = tmp_dir("outbox-lama");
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
    fn inbox_roundtrip_ack_dan_sweep() {
        let dir = tmp_dir("inbox-roundtrip");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();

        store.insert(&inbox_entry("dmarket", "order-1", now)).unwrap();
        store.insert(&inbox_entry("dmarket", "order-2", now + 10)).unwrap();
        store.insert(&inbox_entry("dchat", "msg-1", now + 20)).unwrap();

        // Tertua dulu — pengurasan memutar ulang dalam urutan datang.
        let all = store.list(None, 100);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "order-1");
        assert_eq!(all[2].id, "msg-1");

        assert_eq!(store.list(Some("dmarket"), 100).len(), 2, "filter app");
        assert_eq!(store.list(None, 2).len(), 2, "limit dihormati");

        assert!(store.remove("dmarket", "order-1"), "ack menghapus entri");
        assert!(!store.remove("dmarket", "order-1"), "ack kedua tak menemukan apa pun");
        assert_eq!(store.count(), 2);

        assert_eq!(store.sweep_expired(now + 120_000), 2);
        assert_eq!(store.count(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_menimpa_bukan_menggandakan_app_id_sama() {
        let dir = tmp_dir("inbox-dup");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();
        store.insert(&inbox_entry("dmarket", "order-1", now)).unwrap();
        store.insert(&inbox_entry("dmarket", "order-1", now + 5)).unwrap();
        assert_eq!(store.count(), 1, "(app,id) sama = satu berkas");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_app_dan_id_jahat_tak_keluar_dari_dir() {
        let dir = tmp_dir("inbox-traversal");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        // `app`/`id` datang dari plaintext pengirim — tak boleh menyentuh path apa adanya.
        store
            .insert(&inbox_entry("../../etc", "../../../passwd", now_ms()))
            .unwrap();
        let berkas: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(berkas.len(), 1, "tetap satu berkas DI DALAM dir inbox");
        let nama = berkas[0].file_name().into_string().unwrap();
        assert!(!nama.contains(".."), "nama berkas tak membawa traversal: {nama}");
        // Identitas aslinya tetap utuh di dalam JSON, jadi ack tetap bisa menemukannya.
        assert_eq!(store.list(None, 10)[0].id, "../../../passwd");
        assert!(store.remove("../../etc", "../../../passwd"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn seen_contains_membaca_tanpa_menandai() {
        // `handle_final_delivery` memakai ini supaya penandaan bisa DITUNDA sampai byte-nya
        // mendarat di disk — kalau ia menandai lebih dulu lalu proses mati, pesannya hilang
        // permanen (retry ditolak sbg duplikat).
        let mut seen = SeenSet::default();
        assert!(!seen.contains("dmarket", "order-1"));
        assert!(!seen.contains("dmarket", "order-1"), "membaca tak boleh menandai");
        assert!(seen.insert_if_new("dmarket", "order-1"));
        assert!(seen.contains("dmarket", "order-1"));
    }

    #[test]
    fn inbox_titipan_pertama_menang_tak_ditimpa_pengirim_lain() {
        // `SeenSet` cuma memuat 4096 entri; sesudah entri tergulung keluar, pengirim LAIN
        // bisa mengirim (app,id) yang sama. Isi titipan sah yang belum diambil tak boleh
        // diganti diam-diam.
        let dir = tmp_dir("inbox-tak-ditimpa");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let now = now_ms();
        let mut asli = inbox_entry("dmarket", "order-1", now);
        asli.sender = "a".repeat(64);
        asli.payload = "asli".into();
        store.insert(&asli).unwrap();

        let mut penyusup = inbox_entry("dmarket", "order-1", now + 5);
        penyusup.sender = "b".repeat(64);
        penyusup.payload = "palsu".into();
        store.insert(&penyusup).unwrap();

        let items = store.list(None, 10);
        assert_eq!(items.len(), 1, "tetap satu entri");
        assert_eq!(items[0].payload, "asli", "yang pertama mendarat menang");
        // Ack hanya tahu (app,id) — prefiks pengirim tak boleh membuatnya tak terjangkau.
        assert!(store.remove("dmarket", "order-1"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_jatah_per_pengirim_membatasi_satu_peer() {
        let dir = tmp_dir("inbox-kuota");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let pengirim = "c".repeat(64);
        let lain = "d".repeat(64);

        assert!(store.has_room(&pengirim, 1024), "inbox kosong = muat");
        assert!(
            !store.has_room(&pengirim, DEFAULT_MAX_INBOX_PER_SENDER_BYTES + 1),
            "satu titipan di atas jatah per-pengirim ditolak walau plafon global masih lega"
        );

        // Isi jatah satu pengirim sampai penuh, lalu buktikan pengirim LAIN tetap kebagian —
        // itu inti jatah per-pengirim: peer jahat tak bisa menutup pintu untuk orang lain.
        let mut n = 0;
        while store.has_room(&pengirim, 300_000) && n < 40 {
            let mut e = inbox_entry("dmarket", &format!("id-{n}"), now_ms() + n as i64);
            e.sender = pengirim.clone();
            e.payload = "x".repeat(300_000);
            store.insert(&e).unwrap();
            n += 1;
        }
        assert!(n > 0 && n < 40, "jatah per-pengirim harus mengikat (n={n})");
        assert!(!store.has_room(&pengirim, 300_000), "pengirim itu sudah penuh");
        assert!(store.has_room(&lain, 300_000), "pengirim lain tetap kebagian");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inbox_menyapu_tmp_yatim() {
        let dir = tmp_dir("inbox-tmp");
        std::fs::remove_dir_all(&dir).ok();
        let store = MailboxInboxStore::new(dir.clone()).unwrap();
        let tmp = dir.join("sisa.tmp");
        std::fs::write(&tmp, b"x").unwrap();
        // Baru dibuat = belum yatim (bisa jadi tulisan yang sedang berjalan).
        store.sweep_expired(now_ms());
        assert!(tmp.exists(), ".tmp segar tak boleh disentuh");
        // Dan ia tak ikut menghitung jatah siapa pun.
        assert_eq!(store.count(), 0, "hitungan hanya .json");
        std::fs::remove_dir_all(&dir).ok();
    }
}
