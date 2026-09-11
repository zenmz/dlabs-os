//! Pipa `custody` — titipan BYTE (blob) ke ≤3 kontak lain supaya file tetap sampai walau
//! PENGIRIM tak pernah online lagi. Analogi mailbox (`mailbox.rs::store_via_swarm`) untuk
//! muatan besar: mailbox berhenti di 400KB, blob boleh 64MB, jadi ia butuh store, TTL,
//! kuota, dan LRU sendiri.
//!
//! Beda penting dari mailbox: byte di custody store SELALU ciphertext (ECDH X25519
//! pengirim↔penerima, ChaCha20-Poly1305 per chunk), dan nama file + mime ikut disegel di
//! `sealed`. Penitip cuma tukang gudang — ia tak bisa membaca isi maupun nama file yang
//! dititipkan padanya, dan tak bisa menukarnya tanpa ketahuan (sha256 plaintext hasil
//! dekripsi wajib == `blob_id`).
//!
//! TAPI ia BUKAN tanpa jejak, dan jangan pernah dibaca begitu: yang tetap terlihat penitip
//! adalah siapa-menitip-untuk-siapa, ukuran persis, waktu titip, dan `blob_id` — yang
//! sha256 isi file, jadi ia sidik jari konten (penitip yang kebetulan punya file yang sama
//! bisa mencocokkannya). Rahasia, bukan anonim.
//!
//! Modul ini buta-domain seperti sisa kernel: ia tahu "byte milik siapa untuk siapa",
//! bukan bahwa itu foto DChat.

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

/// ALPN TITIP byte (pengirim→penitip). Gate: `remote_id == header.sender` DAN sender adalah
/// kontak dikenal penitip — sama ketatnya dgn `mailbox::handle_proxy_store`.
pub(crate) const CUSTODY_STORE_ALPN: &[u8] = b"dlabsos/p2p/blob-custody/0";
/// ALPN ANTAR byte (penitip→penerima). Gate SENGAJA beda dari di atas: di sini
/// `remote_id != header.sender` itu NORMAL — yang mengetuk pintu adalah penitip, yang bisa
/// saja orang asing bagi penerima. Yang diverifikasi: tanda tangan ed25519 PENGIRIM ASLI
/// dan `is_known(header.sender)` di sisi penerima. Jangan "rapikan" jadi seragam dgn ALPN
/// titip — menyeragamkannya mematikan seluruh fitur (penitip pasti tertolak).
pub(crate) const CUSTODY_DELIVER_ALPN: &[u8] = b"dlabsos/p2p/blob-custody-deliver/0";

/// Chunk plaintext per frame — sama dengan `blob::CHUNK`.
pub(crate) const CHUNK: usize = 256 * 1024;
/// Batas panjang satu frame di kabel, divalidasi SEBELUM alokasi buffer. Tanpa ini penitip
/// jahat cukup mengirim `len` raksasa untuk membuat penerima meng-alokasi RAM sebesar itu.
/// Sekeluarga dgn `MAX_HEADER` di blob.rs.
pub(crate) const MAX_CUSTODY_FRAME: usize = CHUNK + 64;
/// Batas ciphertext = `MAX_BLOB` + kelonggaran overhead AEAD. 64MB / 256KB = 256 frame,
/// tiap frame +16 byte tag +12 nonce +4 len. Tanpa kelonggaran ini file 64MB PERSIS
/// tertolak di batas — ada test regresinya.
pub(crate) const MAX_CUSTODY_CIPHERTEXT: u64 = crate::blob::MAX_BLOB as u64 + 1024 * 1024;
/// Batas header JSON bertanda tangan.
pub(crate) const MAX_CUSTODY_HEADER: usize = 64 * 1024;
/// Plafon disk custody store. Ini byte MILIK ORANG LAIN di mesin ini, jadi bisa disetel
/// lewat env `P2P_CUSTODY_MAX_BYTES` (pola `LivenessPolicy::from_env`). SENGAJA bukan
/// `config.json`: `P2pService::writeDaemonConfig()` menulis ulang config dgn kunci tetap,
/// field asing terhapus senyap tiap boot.
pub(crate) const DEFAULT_MAX_CUSTODY_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Kuota per pengirim (byte) — satu kontak tak boleh menghabiskan seluruh plafon sendirian.
pub(crate) const MAX_CUSTODY_PER_SENDER_BYTES: u64 = 256 * 1024 * 1024;
/// Kuota jumlah titipan per pasangan (pengirim, penerima).
pub(crate) const MAX_CUSTODY_PER_PAIR: usize = 10;
/// TTL maksimum & default — sama dgn mailbox (7 hari).
pub(crate) const MAX_CUSTODY_TTL_SECS: u64 = 7 * 24 * 3600;
/// Jumlah penitip per file — angka yang sama dgn `MAX_PROXIES_PER_MESSAGE` mailbox.
pub(crate) const MAX_CUSTODIANS: usize = 3;
/// Plafon entri LOKAL (milik kita sendiri, `local: true`). Entri lokal kebal LRU — kalau tak
/// dibatasi terpisah, 100 file 64MB ke kontak offline mengisi 6,4GB dan membuat evict
/// churn: membuang titipan orang lain tiap tick karena total tak pernah turun di bawah cap.
pub(crate) const MAX_LOCAL_CUSTODY_BYTES: u64 = 512 * 1024 * 1024;
/// Batas waktu SATU operasi baca/tulis di kabel. Ini idle-timeout: peer yang diam lebih lama
/// dari ini dianggap mati, sementara transfer lambat-tapi-hidup tetap jalan.
const CUSTODY_IO_TIMEOUT: Duration = Duration::from_secs(30);
/// Plafon TOTAL satu transfer (naik/turun). 64MB dalam 900 detik = lantai ~73 KB/s; di
/// bawah itu memang tak layak diteruskan. Dipakai bersama idle-timeout di atas.
const CUSTODY_STREAM_TIMEOUT: Duration = Duration::from_secs(900);
/// Batas entri di peta backoff — tanpa ini ia tumbuh seumur proses karena penerima titipan
/// bisa endpoint mana pun pilihan pengirim.
const MAX_BACKOFF_ENTRIES: usize = 512;
/// Toleransi beda jam antar mesin untuk `issued_at`. Menolak yang TUA saja tak cukup:
/// pengirimlah yang menandatangani headernya sendiri, jadi kontak jahat tinggal mencetak
/// bundel ber-`issued_at` tahun 2100 (selisihnya negatif → lolos selamanya) lalu
/// mengantarkannya ulang bertahun-tahun kemudian tiap kali penerima menghapus filenya.
const CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;
/// Plafon backoff untuk penerima yang TERJANGKAU. Mereka tetap kena backoff (kalau tidak,
/// penerima online yang selalu menolak akan memonopoli jatah tick selamanya), tapi jangan
/// sampai peer sehat menunggu berjam-jam gara-gara beberapa penolakan sementara.
const REACHABLE_BACKOFF_CAP_MS: i64 = 5 * 60 * 1000;

/// Jawaban offer sebelum byte mengalir. Tiga nilai, bukan dua: tanpa `BUSY` tiga penitip
/// yang menawarkan bersamaan sama-sama mengalirkan 64MB ke penerima yang sama.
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

// --- wire -------------------------------------------------------------------

/// Bagian yang DITANDATANGANI pengirim (ed25519 identitas transport). Ciphertext-nya
/// sendiri di-stream, jadi tak bisa ikut "dikurung" di dalam struct seperti `MailboxWire`
/// — karena itu `ct_sha256` wajib ada di sini: penitip memverifikasi tanda tangan SEBELUM
/// byte mengalir, lalu meng-hash sambil menulis dan membuang yang tak cocok.
///
/// **Nama file & mime TIDAK ada di sini** — keduanya disegel di `sealed` (dienkripsi dgn
/// shared key ECDH yang sama dgn byte-nya). Kalau keduanya polos, penitip tak bisa membaca
/// isi file, tapi bisa membaca "hasil-usg-anak-pertama.jpg", dan itu membuat janji modul ini
/// bohong. Yang tersisa polos hanyalah yang memang dibutuhkan gudang untuk memutuskan
/// (siapa untuk siapa, sebesar apa, sampai kapan).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct CustodyHeader {
    /// sha256 PLAINTEXT — id blob yang dipakai seluruh sistem (`incoming/{blob_id}`).
    pub(crate) blob_id: String,
    pub(crate) recipient: String,
    pub(crate) sender: String,
    pub(crate) sender_enc_pubkey: String,
    /// `{name, mime}` terenkripsi utk penerima (ECDH pengirim↔penerima), HEX. Penitip
    /// menyimpannya apa adanya tanpa pernah bisa membukanya. Hex, bukan `Vec<u8>`: serde_json
    /// menulis Vec sebagai array angka (~4× lebih besar di kabel) dan sisa modul ini memang
    /// konsisten hex.
    #[serde(default)]
    pub(crate) sealed: String,
    #[serde(default)]
    pub(crate) sealed_nonce: String,
    /// Ukuran plaintext.
    pub(crate) size: u64,
    /// Ukuran ciphertext (termasuk framing) — dipakai kuota pre-flight.
    pub(crate) ct_size: u64,
    pub(crate) ct_sha256: String,
    pub(crate) ttl_secs: u64,
    /// Kapan titipan ini dibuat (ms). Ikut ditandatangani → mantan penitip tak bisa
    /// mengantar ulang bundel lama bertahun-tahun kemudian setelah penerima menghapus
    /// filenya (penangkal berbasis "file-nya sudah ada" saja tak cukup — itu lenyap begitu dihapus).
    #[serde(default)]
    pub(crate) issued_at: i64,
    pub(crate) signature: String,
}

/// Isi `sealed` — metadata yang HANYA boleh dibaca penerima.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub(crate) struct CustodySealed {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) mime: String,
}

/// Batas panjang nama & mime yang disegel — keduanya berasal dari query string pemanggil.
pub(crate) const MAX_NAME_LEN: usize = 512;
pub(crate) const MAX_MIME_LEN: usize = 128;

pub(crate) fn seal_meta(shared: &[u8; 32], name: &str, mime: &str) -> Result<(String, String)> {
    let meta = CustodySealed {
        name: name.chars().take(MAX_NAME_LEN).collect(),
        mime: mime.chars().take(MAX_MIME_LEN).collect(),
    };
    let (ct, nonce) = encrypt(shared, &serde_json::to_vec(&meta)?);
    anyhow::ensure!(!ct.is_empty(), "gagal menyegel metadata");
    Ok((to_hex(&ct), to_hex(&nonce)))
}

pub(crate) fn open_meta(shared: &[u8; 32], h: &CustodyHeader) -> CustodySealed {
    // Metadata rusak/absen BUKAN alasan membuang file — byte-nya tetap sah dan terverifikasi
    // sha256. Jatuh ke default: nama kosong, mime octet-stream (sama dgn jalur pull).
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

/// Satu titipan di disk. `.json` ini adalah penanda COMMIT: `.bin` tanpa `.json` diabaikan
/// loader (lihat `CustodyStore::all`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CustodyEntry {
    pub(crate) header: CustodyHeader,
    pub(crate) received_at: i64,
    pub(crate) expires_at: i64,
    /// Berapa penitip yang sudah menerima salinan. HANYA bermakna di entri `local` (milik
    /// pengirim sendiri) — dipakai task replikasi untuk mencoba ulang sampai ≥1.
    #[serde(default)]
    pub(crate) replicas: u32,
    /// `true` = entri milik pengirim sendiri (sumber replikasi + ia jadi penitip dirinya
    /// sendiri, sehingga ikut MENDORONG byte ke penerima saat online, bukan menunggu ditarik).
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
    // Segel metadata ikut ditandatangani → penitip tak bisa menukar nama/mime yang dilihat
    // penerima, walau ia sendiri tak bisa membacanya.
    //
    // PANJANG-PREFIX, bukan pemisah 0. Dgn pemisah, dua field yang bersebelahan bisa
    // dibelah ulang di posisi lain menghasilkan byte tanda tangan yang IDENTIK — penitip
    // lalu bisa MELUCUTI segelnya (nonce jadi tak sah → nama file penerima kosong) tanpa
    // merusak tanda tangan. Panjang-prefix membuat pembelahan itu mustahil.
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

/// Gerbang waktu titipan — SATU fungsi yang dipakai kedua sisi (penitip & penerima) dan
/// oleh testnya. Sengaja bukan predikat yang ditulis ulang di tiga tempat: test yang
/// menyalin logikanya akan tetap hijau walau salah satu gerbang dicabut, dan seluruh
/// rangkaian perbaikan modul ini lahir dari "suite hijau menutupi cacat nyata".
pub(crate) fn custody_time_valid(issued_at: i64, ttl_secs: u64, now: i64) -> bool {
    let ttl = ttl_secs.min(MAX_CUSTODY_TTL_SECS);
    issued_at > 0
        && issued_at <= now + CLOCK_SKEW_MS
        && now - issued_at <= (ttl as i64) * 1000
}

pub(crate) fn verify_custody_signature(h: &CustodyHeader) -> bool {
    crate::util::verify_ed25519(&h.sender, &h.signature, &custody_signing_bytes(h))
}

/// Identitas titipan — sengaja turunan dari (sender, recipient, blob_id) saja, sehingga
/// SAMA di ketiga penitip. Itu yang membuat entri ganda bisa dikenali, dan membuat
/// pengiriman ulang oleh pengirim tidak melahirkan file baru tiap kali.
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

// --- codec ------------------------------------------------------------------
//
// Framing per chunk: [u32 LE frame_len][nonce 12][ciphertext]. `frame_len` = 12 + ct.len().
// Stream berakhir di EOF. Chunk yang di-reorder/dibuang penitip TIDAK terdeteksi per-frame
// (tiap frame AEAD-nya sah sendiri) — penangkalnya satu lapis di atas: sha256 PLAINTEXT
// hasil dekripsi wajib == blob_id. Itu jangkar integritas seluruh fitur ini.

const NONCE_LEN: usize = 12;

/// Enkripsi `src` → `dst`. Mengembalikan `(plain_size, ct_size, ct_sha256, plain_sha256)`.
/// Bekerja atas `AsyncRead`/`AsyncWrite` mana pun (file, `Vec<u8>`, SendStream) — sengaja
/// TIDAK dilas ke `iroh::SendStream` supaya bisa diuji tanpa jaringan.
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
        let n = src.read(&mut buf).await.context("baca sumber")?;
        if n == 0 {
            break;
        }
        plain_hash.update(&buf[..n]);
        plain_size += n as u64;

        let (ct, nonce) = encrypt(shared, &buf[..n]);
        anyhow::ensure!(!ct.is_empty(), "enkripsi chunk gagal");
        let frame_len = (nonce.len() + ct.len()) as u32;
        let len_prefix = frame_len.to_le_bytes();

        dst.write_all(&len_prefix).await.context("tulis len")?;
        dst.write_all(&nonce).await.context("tulis nonce")?;
        dst.write_all(&ct).await.context("tulis ciphertext")?;

        ct_hash.update(len_prefix);
        ct_hash.update(&nonce);
        ct_hash.update(&ct);
        ct_size += 4 + frame_len as u64;
    }
    dst.flush().await.context("flush tujuan")?;

    Ok((
        plain_size,
        ct_size,
        to_hex(ct_hash.finalize().as_slice()),
        to_hex(plain_hash.finalize().as_slice()),
    ))
}

/// Dekripsi `src` → `dst`. Mengembalikan `(plain_size, plain_sha256)`. Pemanggil WAJIB
/// membandingkan `plain_sha256` dengan `blob_id` — itu satu-satunya yang menangkap chunk
/// yang dibuang/ditukar urutannya oleh penitip.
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
            Err(e) => return Err(e).context("baca len frame"),
        }
        let frame_len = u32::from_le_bytes(len_buf) as usize;
        anyhow::ensure!(
            frame_len > NONCE_LEN && frame_len <= MAX_CUSTODY_FRAME,
            "frame_len tak wajar: {frame_len}"
        );
        ct_size += 4 + frame_len as u64;
        anyhow::ensure!(ct_size <= max_ct_bytes, "ciphertext melebihi batas");

        let mut frame = vec![0u8; frame_len];
        src.read_exact(&mut frame).await.context("baca frame")?;
        let (nonce, ct) = frame.split_at(NONCE_LEN);
        let plain = decrypt(shared, ct, nonce).context("dekripsi frame gagal (tamper/kunci salah)")?;

        plain_hash.update(&plain);
        plain_size += plain.len() as u64;
        dst.write_all(&plain).await.context("tulis plaintext")?;
    }
    dst.flush().await.context("flush tujuan")?;

    Ok((plain_size, to_hex(plain_hash.finalize().as_slice())))
}

// --- store ------------------------------------------------------------------

pub(crate) struct CustodyStore {
    dir: PathBuf,
}

impl CustodyStore {
    pub(crate) fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("buat dir custody {dir:?}"))?;
        Ok(Self { dir })
    }

    /// `custody_id` selalu sha256 hex → sekaligus menolak path traversal ('/', '..').
    pub(crate) fn meta_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.json")))
    }
    pub(crate) fn bin_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.bin")))
    }
    /// Nama tmp EKSPLISIT, bukan `util::atomic_write`: helper itu memaksa ekstensi `.tmp`,
    /// jadi `{id}.bin` dan `{id}.json` sama-sama menjadi `{id}.tmp` dan saling menimpa.
    pub(crate) fn part_path(&self, id: &str) -> Option<PathBuf> {
        is_hex64(id).then(|| self.dir.join(format!("{id}.bin.part")))
    }

    /// Commit: tulis meta SESUDAH `.bin` selesai di-rename. Urutan ini yang membuat entri
    /// setengah jadi tak pernah terlihat oleh loader.
    pub(crate) fn commit(&self, id: &str, entry: &CustodyEntry) -> Result<()> {
        let path = self.meta_path(id).context("custody_id tak valid")?;
        let tmp = self.dir.join(format!("{id}.json.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(entry)?).context("tulis meta custody")?;
        std::fs::rename(&tmp, &path).context("rename meta custody")?;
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

    /// SATU `read_dir` untuk seluruh store — jangan pernah memanggil ini per-kontak (pola
    /// `mailbox::list_pending_for_recipient` di `tasks.rs` melakukan itu; masih lolos untuk
    /// titipan ≤512KB, bencana untuk store 2GB).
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
                continue; // meta tanpa byte = sisa gagal, abaikan (dan biar disapu).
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

    /// Termasuk `.part` yang sedang ditulis — kuota harus jujur, kalau tidak transfer
    /// bersamaan bisa melewati plafon berlipat-lipat.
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

    /// `skip` = himpunan in-flight HIDUP, bukan potretnya. Sejak housekeeping jadi task
    /// sendiri, antaran bisa MULAI sesudah potret diambil — dan potret basi berarti sweep
    /// boleh menghapus `.bin` yang sedang dikirim. Karena itu keanggotaannya diperiksa tepat
    /// sebelum tiap penghapusan, bukan sekali di awal.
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
                continue; // entri lokal pengirim = sumber replikasi, bukan beban orang lain.
            }
            let size = entry.header.ct_size + 1024; // + perkiraan meta
            self.remove(&id);
            total = total.saturating_sub(size);
        }
    }

    /// Sapu `.part` yatim (task mati di tengah transfer) yang lebih tua dari `max_age_ms`.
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

// --- pemilihan penitip & sasaran antar (fungsi murni, diuji tanpa jaringan) ---

/// Kandidat penitip: kontak kita, buang diri sendiri & si penerima, ambil ≤`cap`.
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

/// Backoff dial per penerima: 60s → ×2 → mentok 6 jam. Tanpa ini tiga penitip mendial
/// penerima yang mati tiap tick selama 7 hari.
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

/// Pilih titipan yang layak diantar tick ini.
///
/// - `reachable` = sinyal GRATIS yang sudah ada (online_peers ∪ pinned connected ∪ mDNS).
/// - `dead` = penerima yang TERBUKTI mati menurut liveness. Hanya relevan untuk penerima
///   yang kebetulan kontak kita; absen dari kedua set = tetap dicoba (fail-open, doktrin
///   liveness.rs).
/// - `backoff` = `recipient → (next_attempt_ms, attempts)`.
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
        // Backoff berlaku untuk penerima TERJANGKAU juga — hanya tangganya lebih pendek.
        // Kalau dilewati sepenuhnya saat `is_reachable`, itu membuka kelaparan yang
        // sebenarnya: dua penerima yang online tapi terus menjawab BUSY (mis. belum sync
        // kontak pengirim — bisa berhari-hari) menempati kedua slot tick SELAMANYA, dan
        // penerima lain tak pernah kebagian sama sekali.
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
        // Satu titipan per penerima per tick — supaya satu penerima dgn 10 titipan tak
        // memonopoli jatah tick dan penerima lain tak pernah kebagian. TAPI jangan selalu
        // `entries[0]`: urutan `read_dir` stabil, jadi satu titipan yang terus dijawab BUSY
        // (mis. penerima belum sync kontak pengirim — bisa berhari-hari) akan memblokir
        // sembilan titipan lain ke penerima yang sama sampai TTL 7 hari habis. Dirotasi
        // berdasar waktu supaya semuanya kebagian giliran.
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

    // Rotasi ANTAR penerima juga, bukan cuma antar titipan milik satu penerima: `index`
    // adalah BTreeMap (urut hex endpoint_id), jadi tanpa rotasi dua penerima pertama yang
    // memenuhi syarat akan selalu memakan jatah `cap` yang sama tiap tick.
    let step = if now > 0 { (now as usize) / 90_000 } else { 0 };
    if !hot.is_empty() {
        let k = step % hot.len();
        hot.rotate_left(k);
    }
    if !cold.is_empty() {
        let k = step % cold.len();
        cold.rotate_left(k);
    }
    // JATAH TERSISIH untuk `cold`, bukan sekadar diantre di belakang `hot`. Kalau digabung
    // lalu dipotong, dua penerima terjangkau sudah memakan seluruh jatah tiap tick — dan
    // penerima yang OFFLINE (satu-satunya alasan fitur ini ada) bisa duduk berhari-hari
    // tanpa sekali pun dicoba, lalu kedaluwarsa di hari ke-7.
    if cap == 0 {
        return Vec::new();
    }
    let mut out: Vec<DeliveryCandidate> = Vec::new();
    // ⚠️ Kalau `CUSTODY_DELIVER_PER_TICK` pernah diturunkan ke 1, syarat `cap > 1` ini
    // berbalik arti: cold tak akan pernah kebagian sama sekali. Naikkan jatahnya kalau itu
    // terjadi — jangan biarkan cabang ini diam-diam mematikan alasan fitur ini ada.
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

// --- penjaga in-flight ------------------------------------------------------

/// Reservasi berbasis RAII. `Drop`-nya yang penting: task transfer bisa dibatalkan di
/// tengah jalan (koneksi putus, daemon shutdown), dan tanpa guard kuncinya bocor selamanya.
pub(crate) struct InflightGuard {
    set: std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
    key: String,
}

impl InflightGuard {
    /// `None` = kunci sudah dipegang orang lain (bukan error, cuma "sedang sibuk").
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

/// Himpunan in-flight yang bisa dibagi ke `spawn_blocking` — dioper apa adanya (bukan
/// di-clone jadi potret) supaya sweep selalu membaca keadaan TERKINI.
pub(crate) type InflightSet = std::sync::Arc<std::sync::Mutex<HashSet<String>>>;

/// Mutex teracuni (panik saat guard dipegang) TIDAK boleh mematikan fitur secara senyap —
/// dan lebih buruk lagi, `unwrap_or_default()` di sini akan membuat sweep mengira NOL titipan
/// sedang in-flight lalu boleh menghapusnya. `into_inner` memulihkan isinya apa adanya.
fn lock_set(
    set: &std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
) -> std::sync::MutexGuard<'_, HashSet<String>> {
    set.lock().unwrap_or_else(|e| e.into_inner())
}

// --- reservasi kuota (anti-lolos lewat koneksi paralel) ----------------------

/// Kuota pre-flight yang hanya menghitung entri TER-COMMIT bisa dilewati berlipat: N stream
/// serentak sama-sama melihat total lama, semuanya lolos, dan byte-nya baru terhitung
/// setelah ditulis. Satu kontak dgn 500 koneksi @65MB = ~32GB mendarat sebelum satu commit
/// pun. Reservasi ini dinaikkan SEBELUM kita menjawab "kirim" dan dilepas oleh `Drop`.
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
    /// `None` = melewati plafon kalau ditambahkan (committed + reserved + bytes).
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
        // `saturating_add`, BUKAN `+`. Profil rilis tak menyetel `overflow-checks`, jadi
        // penjumlahan telanjang membungkus diam-diam: angka besar apa pun (mis. sentinel
        // "anggap penuh") justru menghasilkan total KECIL dan meloloskan reservasi. Plafon
        // tak boleh pernah dilewati gara-gara aritmetika.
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

// --- helper I/O bertimeout ---------------------------------------------------
//
// Tak satu pun operasi kabel di modul ini boleh menunggu selamanya. Yang paling mahal:
// `push_to_custodians` dipanggil INLINE di tick, jadi satu kontak yang menjawab lalu diam
// membekukan SELURUH task custody (antaran, sweep, evict) sampai daemon restart — senyap,
// tanpa log.

async fn recv_exact(recv: &mut iroh::endpoint::RecvStream, buf: &mut [u8]) -> Result<()> {
    tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read_exact(buf))
        .await
        .context("baca: peer diam melewati batas")??;
    Ok(())
}

async fn send_all(send: &mut iroh::endpoint::SendStream, buf: &[u8]) -> Result<()> {
    tokio::time::timeout(CUSTODY_IO_TIMEOUT, send.write_all(buf))
        .await
        .context("tulis: peer berhenti membaca melewati batas")??;
    Ok(())
}

async fn recv_to_end(recv: &mut iroh::endpoint::RecvStream, max: usize) -> Result<Vec<u8>> {
    Ok(tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read_to_end(max))
        .await
        .context("baca balasan: timeout")??)
}

// --- sisi PENGIRIM: siapkan ciphertext + titipkan ke ≤3 kontak ---------------

const CUSTODY_DIAL_TIMEOUT: Duration = Duration::from_secs(15);

/// Dipanggil dari jalur `queued` `send_blob` (peer tak terjangkau). Best-effort penuh:
/// kegagalan apa pun di sini TIDAK boleh mengubah balasan HTTP ke pemanggil — file tetap
/// bisa ditarik lewat `BLOB_PULL_ALPN` seperti sebelumnya.
pub(crate) fn spawn_replication(node: Node, recipient: String, blob_id: String, name: String, mime: String) {
    tokio::spawn(async move {
        match prepare_local_entry(&node, &recipient, &blob_id, &name, &mime).await {
            Ok((custody_id, entry)) => {
                let n = push_to_custodians(&node, &custody_id, &entry).await;
                info!(blob_id = %blob_id, recipient = %recipient, replicas = n, "custody: replikasi selesai");
            }
            Err(e) => warn!(blob_id = %blob_id, recipient = %recipient, error = %e, "custody: gagal siapkan titipan"),
        }
    });
}

/// Enkripsi salinan lokal `incoming/{blob_id}` → `custody/{custody_id}.bin` + meta
/// bertanda tangan. Pengirim menyimpan entrinya SENDIRI (`local: true`) karena dua alasan:
/// (a) sumber replikasi ulang kalau semua kontak sedang offline — mailbox tak punya ini dan
/// karenanya gagal persis pada skenario "laptopku tertutup", dan (b) pengirim ikut jadi
/// penitip dirinya sendiri sehingga ia MENDORONG byte saat penerima online, bukan menunggu
/// ditarik.
pub(crate) async fn prepare_local_entry(
    node: &Node,
    recipient: &str,
    blob_id: &str,
    name: &str,
    mime: &str,
) -> Result<(String, CustodyEntry)> {
    anyhow::ensure!(is_hex64(blob_id), "blob_id tak valid");
    anyhow::ensure!(is_hex64(recipient), "recipient bukan endpoint_id valid");
    anyhow::ensure!(recipient != node.self_id, "recipient tak boleh diri sendiri");

    let custody_id = custody_id_of(&node.self_id, recipient, blob_id);
    if let Some(entry) = node.custody.get(&custody_id) {
        return Ok((custody_id, entry)); // sudah pernah disiapkan — jangan enkripsi ulang.
    }

    // Ambil enc_pubkey lalu LEPAS guard sebelum kerja berat (aturan lock custody.rs).
    let recipient_enc_pubkey = {
        let mut store = node.contacts.lock().await;
        store.enc_pubkey_of(recipient)
    };
    // Belum punya enc_pubkey = kontak belum ter-sync. Bukan kegagalan kirim: file tetap
    // jatuh ke jalur pull lama.
    let recipient_enc_pubkey = recipient_enc_pubkey.context("recipient belum punya enc_pubkey")?;
    let shared = crate::crypto::derive_shared_key(&node.enc_secret, &recipient_enc_pubkey)
        .context("enc_pubkey recipient tak valid")?;

    let _guard = InflightGuard::try_acquire(&node.custody_inflight, &custody_id)
        .context("titipan ini sedang disiapkan task lain")?;

    // Entri lokal kebal LRU (ia sumber replikasi kita sendiri), jadi ia butuh plafonnya
    // sendiri — kalau tidak, mengirim banyak file besar ke kontak offline mengisi disk tanpa
    // perlawanan DAN membuat evict membuang titipan orang lain tiap tick sia-sia.
    let store = node.custody.clone();
    // Pemeriksaan yang GAGAL harus menolak, bukan jatuh ke 0 — `unwrap_or(0)` di sini
    // membuat plafon selalu lolos persis saat sistem sedang bermasalah. Sekeluarga dgn
    // sentinel `u64::MAX` yang sudah dicabut di jalur reservasi.
    let local_bytes = tokio::task::spawn_blocking(move || {
        store
            .all()
            .into_iter()
            .filter(|(_, e)| e.local)
            .map(|(_, e)| e.header.ct_size)
            .sum::<u64>()
    })
    .await
    .map_err(|_| anyhow::anyhow!("pemeriksaan plafon lokal gagal"))?;
    anyhow::ensure!(
        local_bytes < MAX_LOCAL_CUSTODY_BYTES,
        "plafon titipan lokal penuh ({local_bytes} byte) — file tetap bisa ditarik lewat jalur pull"
    );

    let src_path = node.incoming_dir.join(blob_id);
    // Menyiapkan titipan = memakai byte ini. Sentuh supaya blob yang sedang direplikasi tak
    // turun ke dasar antrean LRU justru saat ia paling dibutuhkan. (Ia asal-lokal, jadi kebal
    // LRU biasa — sentuhan ini yang menentukan urutannya di plafon lokal.)
    crate::blob_store::note_access(&node.blob_atime, blob_id, now_ms());
    let part_path = node.custody.part_path(&custody_id).context("custody_id tak valid")?;
    let bin_path = node.custody.bin_path(&custody_id).context("custody_id tak valid")?;

    let mut src = tokio::fs::File::open(&src_path)
        .await
        .with_context(|| format!("buka salinan lokal {src_path:?}"))?;
    let mut dst = tokio::fs::File::create(&part_path).await.context("buat .part")?;
    let encoded = encrypt_stream(&shared, &mut src, &mut dst).await;
    dst.sync_all().await.ok();
    drop(dst);
    // `.part` WAJIB dibersihkan di jalur gagal juga — kalau tidak ia jadi sampah yang
    // menghitung ke kuota sampai sapuan sejam kemudian.
    let (size, ct_size, ct_sha256, plain_sha256) = match encoded {
        Ok(v) => v,
        Err(e) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(e);
        }
    };

    if plain_sha256 != blob_id || ct_size > MAX_CUSTODY_CIPHERTEXT {
        let _ = tokio::fs::remove_file(&part_path).await;
        anyhow::bail!("salinan lokal tak cocok blob_id atau ciphertext melebihi batas");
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

/// Titipkan ke ≤3 kontak, BERURUTAN (bukan paralel): satu file dibaca ulang dari disk per
/// penitip, puncak RAM tetap ~256KB dan kita tak melahirkan tiga transfer 64MB serentak.
/// Mengembalikan jumlah penitip yang menerima.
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
        warn!(custody_id = %custody_id, "custody: tak ada kandidat penitip (kontak kosong)");
        return 0;
    }

    // Guard dipegang SELAMA replikasi: fungsi ini juga dipanggil dari tick, dan tanpa guard
    // sweep/evict yang jalan bersamaan boleh membuang entri ini di tengah transfer — lalu
    // `commit` di bawah MENGHIDUPKANNYA kembali sebagai `.json` tanpa `.bin`, yatim yang
    // tak pernah tersapu oleh mekanisme mana pun.
    let Some(_guard) = InflightGuard::try_acquire(&node.custody_inflight, custody_id) else {
        return 0;
    };

    let mut stored = 0u32;
    for candidate in candidates {
        let Ok(peer) = candidate.parse::<EndpointId>() else {
            continue;
        };
        // Timeout menyeluruh per penitip. Ini yang paling penting di seluruh modul:
        // `push_to_custodians` dipanggil INLINE dari tick, jadi satu kontak yang menjawab
        // "kirim" lalu berhenti membaca akan membekukan SELURUH task custody — antaran,
        // sweep, evict — sampai daemon restart, senyap tanpa log.
        match tokio::time::timeout(
            CUSTODY_STREAM_TIMEOUT,
            push_one(node, peer, custody_id, entry),
        )
        .await
        {
            Ok(Ok(true)) => stored += 1,
            Ok(Ok(false)) => info!(custodian = %candidate, custody_id = %custody_id, "custody: penitip menolak"),
            Ok(Err(e)) => info!(custodian = %candidate, error = %e, "custody: penitip tak terjangkau"),
            Err(_) => warn!(custodian = %candidate, "custody: penitip melewati batas waktu, dilepas"),
        }
    }

    if stored > 0 {
        // Jangan commit kalau byte-nya sudah tak ada (mis. TTL habis & tersapu selagi kita
        // mengirim) — itu justru yang melahirkan `.json` yatim.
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
        warn!(custody_id = %custody_id, "custody: nol penitip — akan dicoba lagi tick berikutnya");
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
    anyhow::ensure!(header.len() <= MAX_CUSTODY_HEADER, "header terlalu besar");
    send_all(&mut send, &(header.len() as u32).to_le_bytes()).await?;
    send_all(&mut send, &header).await?;

    // Penitip memutuskan SEBELUM byte mengalir (kuota/trust/tanda tangan) — kalau tidak,
    // 64MB melintasi kabel cuma untuk ditolak di ujung.
    let mut verdict = [0u8; 1];
    recv_exact(&mut recv, &mut verdict).await?;
    if verdict[0] != OFFER_SEND {
        return Ok(false);
    }

    let bin_path = node.custody.bin_path(custody_id).context("custody_id tak valid")?;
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

// --- sisi PENITIP: terima titipan --------------------------------------------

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
        // Gate SEBELUM baca apa pun: hanya kontak dikenal boleh menitip di gudang kita.
        let known = self.node.contacts.lock().await.is_known(&from);
        if !known {
            warn!(from = %from, "custody: tolak titipan, penitip bukan kontak dikenal");
            return Ok(());
        }
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = accept_one(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "custody: penerimaan titipan gagal");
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
        "header_len tak wajar"
    );
    let mut header_buf = vec![0u8; header_len];
    recv_exact(recv, &mut header_buf).await?;
    let header: CustodyHeader = serde_json::from_slice(&header_buf)?;

    // Identitas koneksi WAJIB cocok pengirim di header (pola `handle_proxy_store`).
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
        info!(from = %from, "custody: titipan ditolak (header tak sah/kedaluwarsa)");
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

    // Kuota PRE-FLIGHT — semua di `spawn_blocking` karena tiap pemeriksaan menyapu direktori.
    let store = node.custody.clone();
    let (sender, recipient, ct_size) = (
        header.sender.clone(),
        header.recipient.clone(),
        header.ct_size,
    );
    let skip = node.custody_inflight.clone();
    let cap = max_custody_total_bytes();
    // Ukur DULU, jangan mengusir apa pun sebelum tahu tawaran ini bakal diterima: kalau
    // evict jalan lebih dulu, penawaran ~200 byte yang PASTI ditolak tetap menghancurkan
    // titipan orang lain — penggerus lambat yang gratis bagi penyerang.
    let store2 = store.clone();
    let (sender2, recipient2) = (sender.clone(), recipient.clone());
    let measured = tokio::task::spawn_blocking(move || {
        if store2.count_for_pair(&sender2, &recipient2) >= MAX_CUSTODY_PER_PAIR {
            return Err("kuota titipan per pasangan penuh");
        }
        Ok((store2.total_disk_bytes(), store2.bytes_for_sender(&sender2)))
    })
    .await
    .unwrap_or(Err("pemeriksaan kuota gagal"));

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
                    // Baru sekarang boleh mengusir yang tertua, lalu coba SEKALI lagi.
                    // Kegagalan pemeriksaan ditolak EKSPLISIT — jangan diwakili angka
                    // sentinel: "anggap penuh" yang diwakili u64::MAX justru meluap jadi
                    // angka kecil di rilis dan meloloskan semuanya.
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
                        .ok_or("kuota/plafon penuh (termasuk yang sedang mengalir)"),
                        Err(_) => Err("pemeriksaan kuota gagal"),
                    }
                }
            }
        }
        Err(e) => Err(e),
    };
    // Reservasi dipegang SAMPAI commit: angka ter-commit saja tak cukup, karena N stream
    // serentak sama-sama membaca total lama dan semuanya lolos.
    let _reservation = match reservation {
        Ok(r) => r,
        Err(reason) => {
            info!(from = %from, reason, "custody: titipan ditolak");
            send_all(send, &[OFFER_HAVE]).await.ok();
            send.finish().ok();
            return Ok(());
        }
    };

    send_all(send, &[OFFER_SEND]).await?;

    let part_path = node.custody.part_path(&custody_id).context("custody_id tak valid")?;
    let bin_path = node.custody.bin_path(&custody_id).context("custody_id tak valid")?;
    let mut file = tokio::fs::File::create(&part_path).await?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut buf = vec![0u8; CHUNK];
    let outcome: Result<()> = async {
        loop {
            // Idle-timeout per baca: peer yang diam di tengah transfer tak boleh menahan
            // task ini selamanya, sementara transfer lambat-tapi-hidup tetap jalan.
            let n = match tokio::time::timeout(CUSTODY_IO_TIMEOUT, recv.read(&mut buf))
                .await
                .context("baca byte titipan: peer diam melewati batas")??
            {
                Some(n) if n > 0 => n,
                _ => break,
            };
            received += n as u64;
            anyhow::ensure!(received <= header.ct_size, "byte melebihi ct_size di header");
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).await?;
        }
        file.flush().await?;
        anyhow::ensure!(received == header.ct_size, "byte kurang dari ct_size");
        anyhow::ensure!(
            to_hex(hasher.finalize().as_slice()) == header.ct_sha256,
            "ct_sha256 tak cocok header bertanda tangan"
        );
        Ok(())
    }
    .await;
    drop(file);

    if let Err(e) = outcome {
        let _ = tokio::fs::remove_file(&part_path).await;
        warn!(from = %from, error = %e, "custody: byte titipan ditolak");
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
    info!(from = %from, custody_id = %custody_id, bytes = received, "custody: titipan diterima");

    send_all(send, br#"{"ok":true}"#).await?;
    send.finish().ok();
    Ok(())
}

// --- sisi PENERIMA: terima antaran dari penitip -------------------------------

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
        // Bukti hidup HANYA untuk kontak. Pengetuk di sini bisa orang asing, dan liveness
        // adalah pengamatan tentang kontak kita — menyemainya utk orang asing cuma
        // mencemari data yang `retain_known` harus pangkas lagi tiap tick.
        if self.node.contacts.lock().await.is_known(&from) {
            crate::liveness::mark_alive(&self.node, &from).await;
        }
        // SENGAJA TANPA gate `is_known(from)` — beda dari ALPN titip di atas. Yang mengetuk
        // di sini adalah PENITIP, yang bisa saja asing bagi kita; yang harus dikenal adalah
        // PENGIRIM ASLI di dalam header (diperiksa di `receive_one_custody`). Menambahkan
        // gate kontak di sini akan mematikan seluruh fitur secara senyap.
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            if let Err(e) = receive_one_custody(&self.node, &from, &mut send, &mut recv).await {
                warn!(from = %from, error = %e, "custody: antaran gagal di tengah jalan");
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
    // Jalur ini TAK punya gate kontak (lihat komentar di atas), jadi siapa pun di internet
    // bisa mengetuk — tiap baca WAJIB bertimeout, kalau tidak `[u32 len]` lalu diam sudah
    // cukup untuk menahan satu task + buffer per koneksi tanpa batas.
    let mut len_buf = [0u8; 4];
    recv_exact(recv, &mut len_buf).await?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    anyhow::ensure!(
        header_len > 0 && header_len <= MAX_CUSTODY_HEADER,
        "header_len tak wajar"
    );
    let mut header_buf = vec![0u8; header_len];
    recv_exact(recv, &mut header_buf).await?;
    let header: CustodyHeader = serde_json::from_slice(&header_buf)?;

    let finish = |send: &mut iroh::endpoint::SendStream| {
        let _ = send.finish();
    };

    // Sampah yang tak mungkin jadi benar → jawab HAVE supaya penitip membuangnya.
    // `issued_at` menutup replay: tanpa itu penangkalnya cuma "file-nya sudah ada", yang
    // lenyap begitu user menghapus filenya — mantan penitip bisa memunculkannya lagi
    // sebagai pesan baru bertahun-tahun kemudian.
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
        info!(from = %from, "custody: antaran ditolak (header tak sah/kedaluwarsa)");
        send_all(send, &[OFFER_HAVE]).await.ok();
        finish(send);
        return Ok(());
    }

    // Pengirim asli belum jadi kontak kita (mis. directory belum ter-sync) → BUSY, bukan
    // HAVE: keadaannya bisa berubah, jangan suruh penitip membuang byte-nya.
    // Guard-nya diambil ke variabel dulu: `if node.contacts.lock().await…` menahan lock
    // sampai AKHIR blok if — termasuk `write_all().await` di dalamnya.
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

    // Reservasi: tanpa ini tiga penitip yang menawarkan bersamaan sama-sama mengalirkan
    // 64MB yang sama. Cek `final_path.exists()` di atas cuma menutup kasus berurutan.
    // Kunci ini juga dihormati `blob::pull_blob`, sehingga byte yang sedang mendarat lewat
    // custody tak ditarik ulang lewat jalur pull — kalau ditarik ulang, itu memicu event
    // `file` ganda → pesan dobel di DChat.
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
    // enc_pubkey di header harus SAMA dengan yang ada di directory kita — kalau tidak,
    // penitip (atau siapa pun) sedang menawarkan byte dgn kunci yang bukan milik pengirim.
    let Some(shared) = shared else {
        send_all(send, &[OFFER_BUSY]).await.ok();
        finish(send);
        return Ok(());
    };
    // Nama & mime baru terbaca DI SINI — keduanya disegel untuk kita, penitip tak pernah
    // bisa membacanya.
    let meta = open_meta(&shared, &header);

    send_all(send, &[OFFER_SEND]).await?;

    let tmp_path = node.incoming_dir.join(format!("{}.custody.tmp", crate::util::next_ts()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let outcome: Result<u64> = tokio::time::timeout(CUSTODY_STREAM_TIMEOUT, async {
        // `take` berhenti tepat di `ct_size` byte — tanpa itu `decrypt_stream` membaca
        // sampai FIN dan penitip bisa menempelkan byte tambahan sesudah muatan sah.
        let mut reader = (&mut *recv).take(header.ct_size);
        let (plain_size, plain_sha256) =
            decrypt_stream(&shared, &mut reader, &mut file, MAX_CUSTODY_CIPHERTEXT).await?;
        // JANGKAR INTEGRITAS: penitip tak bisa menukar/membuang/menyusun ulang chunk tanpa
        // ketahuan di sini. Jangan pernah melewatkan pemeriksaan ini.
        anyhow::ensure!(plain_sha256 == header.blob_id, "sha256 plaintext ≠ blob_id");
        anyhow::ensure!(plain_size == header.size, "ukuran plaintext ≠ header");
        Ok(plain_size)
    })
    .await
    .unwrap_or_else(|_| Err(anyhow::anyhow!("antaran melewati batas waktu total")));
    drop(file);

    let plain_size = match outcome {
        Ok(n) => n,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            warn!(from = %from, error = %e, "custody: antaran ditolak setelah dekripsi");
            send_all(send, br#"{"ok":false}"#).await.ok();
            finish(send);
            return Ok(());
        }
    };

    tokio::fs::rename(&tmp_path, &final_path).await?;
    // `.mime` WAJIB — `get_blob` membacanya; tanpa itu gambar/video/voice render rusak.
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

    // `from` = PENGIRIM ASLI, bukan penitip. FE `onFile` memang tak memakainya, tapi
    // `retryMissingBlobsFrom(peer)` memakai author — mengisi penitip di sini adalah bohong
    // yang akan menggigit. Bentuk event sengaja identik dgn jalur `blob::receive_one`
    // supaya sisi browser & PHP tak perlu tahu jalur custody ada.
    emit(
        &node.events,
        json!({
            "type": "file", "from": header.sender, "name": meta.name,
            "mime": mime, "size": plain_size, "id": header.blob_id, "via": "custody",
        }),
    );
    info!(
        from = %from, sender = %header.sender, blob_id = %header.blob_id,
        "custody: byte mendarat lewat penitip"
    );

    send_all(send, br#"{"ok":true}"#).await?;
    finish(send);
    Ok(())
}

// --- task pengantaran --------------------------------------------------------

/// Interval tick. SENGAJA task sendiri, bukan menumpang `spawn_maintenance`: satu antaran
/// 64MB di link lambat bisa lebih lama dari satu tick maintenance, dan kalau inline ia
/// menunda contact-sync, probe liveness, dan sweep untuk seluruh daemon.
const CUSTODY_TICK: Duration = Duration::from_secs(90);
/// Berapa antaran yang boleh jalan per tick — plafon wall-clock & bandwidth.
const CUSTODY_DELIVER_PER_TICK: usize = 2;
/// Plafon satu antaran (dial + seluruh byte). Sengaja selonggar `CUSTODY_STREAM_TIMEOUT`:
/// di link lambat (mis. ~200 KB/s), file 64MB butuh jauh lebih dari beberapa menit untuk
/// tuntas. Plafon yang ketat memutus antaran sebelum selesai, dan karena tak ada resume,
/// tiap percobaan yang gagal membuang seluruh byte yang sudah mengalir — titipan bisa
/// kedaluwarsa lewat berkali-kali percobaan tanpa pernah sampai. Yang menjaga peer mandek
/// tetap ketat adalah idle-timeout per operasi (`CUSTODY_IO_TIMEOUT`), bukan angka total ini.
const CUSTODY_DELIVER_TIMEOUT: Duration = Duration::from_secs(960);
/// Berapa entri lokal yang boleh dicoba-replikasi-ulang per tick (tiap satu = sampai 3 dial).
const CUSTODY_REPLICATE_PER_TICK: usize = 2;
/// `.part`/`.tmp` yatim yang lebih tua dari ini disapu.
const STALE_PART_MS: i64 = 3600 * 1000;

pub(crate) fn spawn_custody_delivery(node: Node) {
    let sweeper = node.clone();
    // Housekeeping TASK SENDIRI, bukan ekor dari tick antaran. Dgn timeout yang ada, satu
    // tick antaran bisa sah-sah saja memakan ~2 jam (2 antaran × 960s + 2 replikasi × 3
    // penitip × 900s) tanpa peer jahat sama sekali — cukup tiga kontak di link lambat-tapi-
    // hidup. Kalau sweep menumpang di belakangnya, selama itu tak ada sweep TTL, tak ada
    // sapuan `.part`/`.tmp`, tak ada evict — dan `.part` yatim IKUT dihitung kuota, jadi
    // plafonnya berbohong ke arah yang salah persis saat store sedang sibuk.
    tokio::spawn(async move {
        // Offset setengah tick murni higienis, JANGAN diandalkan: fasenya toh tak stabil
        // (kedua loop tidur SESUDAH kerja, dan `custody_tick` bisa memakan jauh lebih dari
        // satu tick). Yang benar-benar menjaga adalah pemeriksaan in-flight tepat sebelum
        // tiap penghapusan di `sweep_expired`/`evict_lru_until_under` — mutex yang sama
        // dengan `InflightGuard`, jadi jendelanya tertutup, bukan dipersempit.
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
        // Sinyal keterjangkauan yang GRATIS (sudah in-memory) — dial baru dipakai sebagai
        // upaya terakhir, lewat offer handshake yang cuma ~200 byte.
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
            // Guard diambil SEBELUM dial, bukan di dalam `deliver_one` sesudah offer:
            // selama jendela dial+offer (belasan detik) custody_id tak masuk daftar skip,
            // jadi `evict_lru_until_under` dari penerimaan paralel boleh membuangnya —
            // titipan lenyap beberapa milidetik sebelum sampai.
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
                    info!(custody_id = %target.custody_id, "custody: titipan tuntas diantar");
                }
                Ok(Ok(false)) => bump_backoff(node, &target.recipient).await,
                Ok(Err(e)) => {
                    info!(recipient = %target.recipient, error = %e, "custody: antaran gagal");
                    bump_backoff(node, &target.recipient).await;
                }
                Err(_) => {
                    warn!(recipient = %target.recipient, "custody: antaran melewati batas waktu");
                    bump_backoff(node, &target.recipient).await;
                }
            }
        }
    }

    // Replikasi ulang entri lokal yang belum punya satu penitip pun. Mailbox TIDAK punya
    // ini (`store_via_swarm` sekali coba lalu menyerah) — dan tanpa ini fitur custody gagal
    // persis pada skenario yang jadi alasannya ada: semua kontak kebetulan offline saat
    // file dikirim.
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

/// Housekeeping murni — tak pernah menyentuh jaringan, jadi tak pernah bisa tertahan oleh
/// transfer yang sedang berjalan. Lihat alasannya di `spawn_custody_delivery`.
async fn custody_sweep(node: &Node) {
    let now = now_ms();
    let store = node.custody.clone();
    let skip = node.custody_inflight.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let expired = store.sweep_expired(now, &skip);
        let parts = store.sweep_stale_parts(now, STALE_PART_MS);
        store.evict_lru_until_under(max_custody_total_bytes(), &skip);
        if expired > 0 || parts > 0 {
            info!(expired, parts, "custody: sweep periodik");
        }
    })
    .await;
}

async fn bump_backoff(node: &Node, recipient: &str) {
    let mut map = node.custody_backoff.lock().await;
    let attempts = map.get(recipient).map(|(_, a)| a.saturating_add(1)).unwrap_or(0);
    let next = now_ms() + backoff_delay_ms(attempts);
    map.insert(recipient.to_string(), (next, attempts));
    // Peta ini bertumbuh seumur proses kalau dibiarkan — penerima titipan bisa endpoint mana
    // pun pilihan pengirim, jadi ia bukan himpunan yang terbatas seperti daftar kontak.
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

// Sapuan `.tmp` di `incoming/` hidup di `blob_store::sweep_stale_tmp`, bukan di sini —
// dua pemilik untuk satu direktori adalah cara termudah membuat aturan penghapusan
// menyimpang diam-diam.

/// `Ok(true)` = titipan boleh dihapus (mendarat, atau penerima sudah punya).
/// `Ok(false)` = penerima menyuruh coba lagi nanti.
async fn deliver_one(node: &Node, custody_id: &str, entry: &CustodyEntry) -> Result<bool> {
    let peer: EndpointId = entry.header.recipient.parse().context("recipient tak valid")?;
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
    anyhow::ensure!(header.len() <= MAX_CUSTODY_HEADER, "header terlalu besar");
    send_all(&mut send, &(header.len() as u32).to_le_bytes()).await?;
    send_all(&mut send, &header).await?;

    let mut verdict = [0u8; 1];
    recv_exact(&mut recv, &mut verdict).await?;
    match verdict[0] {
        OFFER_HAVE => return Ok(true), // sudah punya = sukses, bukan gagal.
        OFFER_BUSY => return Ok(false),
        OFFER_SEND => {}
        other => anyhow::bail!("jawaban offer tak dikenal: {other}"),
    }

    // Guard-nya sudah dipegang pemanggil (`custody_tick`) SEJAK SEBELUM dial — lihat
    // komentar di sana; mengambilnya di sini akan gagal karena kunci sudah dipegang.
    let bin_path = node.custody.bin_path(custody_id).context("custody_id tak valid")?;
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

// --- HTTP -------------------------------------------------------------------

/// `GET /custody/status` — `{count, bytes}`. Bukan kemewahan: tanpa ini uji e2e hanya bisa
/// `docker exec ls`.
pub(crate) async fn custody_status(State(node): State<Node>) -> impl IntoResponse {
    let store = node.custody.clone();
    // Pengukuran yang gagal TIDAK boleh terbaca sebagai "store kosong": endpoint ini ada
    // persis untuk diassert e2e, dan `(0, 0)` akan lolos hijau di skenario "sudah terkirim
    // & terhapus" — hijau yang berbohong.
    match tokio::task::spawn_blocking(move || store.status()).await {
        Ok((count, bytes)) => Json(json!({
            "ok": true, "count": count, "bytes": bytes, "cap": max_custody_total_bytes(),
        }))
        .into_response(),
        Err(_) => (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "gagal membaca custody store" })),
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

    /// Menaruh entri lengkap (meta + bin) langsung ke store — pengganti jalur kabel.
    fn seed(store: &CustodyStore, id: &str, entry: &CustodyEntry, bin_len: usize) {
        std::fs::write(store.bin_path(id).unwrap(), vec![7u8; bin_len]).unwrap();
        store.commit(id, entry).unwrap();
    }

    #[tokio::test]
    async fn chunked_roundtrip_hash_equals_blob_id() {
        let (ka, kb) = shared_pair();
        // > 2 chunk supaya framing benar-benar diuji, bukan cuma satu frame.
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
        assert_eq!(out, plain, "plaintext harus utuh");
        assert_eq!(osize, psize);
        assert_eq!(ohash, plain_hash, "hash plaintext = blob_id, jangkar integritas");
    }

    /// Frame yang ditukar urutannya tetap sah per-AEAD — yang menangkapnya HANYA hash
    /// plaintext. Ini test yang membuktikan jangkarnya benar-benar bekerja.
    #[tokio::test]
    async fn chunk_reorder_terdeteksi() {
        let (ka, kb) = shared_pair();
        let plain: Vec<u8> = (0..(CHUNK * 2)).map(|i| (i % 97) as u8).collect();
        let mut ct = Vec::new();
        let (_, _, _, plain_hash) = encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();

        // Pecah jadi frame lalu balik urutannya.
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut i = 0;
        while i < ct.len() {
            let len = u32::from_le_bytes(ct[i..i + 4].try_into().unwrap()) as usize;
            frames.push(ct[i..i + 4 + len].to_vec());
            i += 4 + len;
        }
        assert!(frames.len() >= 2, "butuh ≥2 frame utk uji reorder");
        frames.reverse();
        let swapped: Vec<u8> = frames.concat();

        let mut out = Vec::new();
        let (_, ohash) =
            decrypt_stream(&kb, &mut swapped.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT)
                .await
                .unwrap();
        assert_ne!(ohash, plain_hash, "reorder WAJIB mengubah hash plaintext");
    }

    #[tokio::test]
    async fn chunk_hilang_terdeteksi() {
        let (ka, kb) = shared_pair();
        let plain: Vec<u8> = (0..(CHUNK * 2)).map(|i| (i % 89) as u8).collect();
        let mut ct = Vec::new();
        let (_, _, _, plain_hash) = encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();

        let first_len = u32::from_le_bytes(ct[0..4].try_into().unwrap()) as usize;
        let truncated = ct[..4 + first_len].to_vec(); // frame kedua dibuang

        let mut out = Vec::new();
        let (_, ohash) =
            decrypt_stream(&kb, &mut truncated.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT)
                .await
                .unwrap();
        assert_ne!(ohash, plain_hash, "chunk hilang WAJIB terdeteksi lewat hash");
    }

    #[tokio::test]
    async fn tamper_ciphertext_gagal_aead() {
        let (ka, kb) = shared_pair();
        let plain = vec![3u8; 1000];
        let mut ct = Vec::new();
        encrypt_stream(&ka, &mut plain.as_slice(), &mut ct).await.unwrap();
        let last = ct.len() - 1;
        ct[last] ^= 0xff;

        let mut out = Vec::new();
        let res = decrypt_stream(&kb, &mut ct.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT).await;
        assert!(res.is_err(), "tag AEAD rusak harus gagal, bukan diam-diam lolos");
    }

    #[tokio::test]
    async fn frame_len_di_atas_max_ditolak() {
        let (_, kb) = shared_pair();
        // Klaim frame raksasa TANPA byte-nya: kalau alokasi terjadi sebelum validasi,
        // ini yang meledakkan RAM di produksi.
        let mut evil = Vec::new();
        evil.extend_from_slice(&(u32::MAX).to_le_bytes());
        let mut out = Vec::new();
        let res = decrypt_stream(&kb, &mut evil.as_slice(), &mut out, MAX_CUSTODY_CIPHERTEXT).await;
        assert!(res.is_err(), "frame_len di atas MAX_CUSTODY_FRAME harus ditolak");
    }

    #[tokio::test]
    async fn ciphertext_max_memberi_ruang_overhead_aead() {
        // Regresi eksplisit: file 64MB PERSIS harus muat. Overhead = 32 byte per 256KB.
        let frames = (crate::blob::MAX_BLOB as u64).div_ceil(CHUNK as u64);
        let overhead = frames * (4 + NONCE_LEN as u64 + 16);
        assert!(
            crate::blob::MAX_BLOB as u64 + overhead <= MAX_CUSTODY_CIPHERTEXT,
            "MAX_CUSTODY_CIPHERTEXT terlalu ketat: butuh {overhead} byte overhead"
        );
    }

    #[test]
    fn signing_bytes_menutupi_ct_sha256_segel_dan_waktu() {
        let base = header_fixture();
        let mut m = base.clone();
        m.sealed = "aabb".repeat(8);
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&m), "segel wajib tertutup");

        let mut w = base.clone();
        w.issued_at += 1;
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&w), "issued_at wajib tertutup");

        let mut c = base.clone();
        c.ct_sha256 = "f".repeat(64);
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&c), "ct_sha256 wajib tertutup");

        let mut s = base.clone();
        s.size = 11;
        assert_ne!(custody_signing_bytes(&base), custody_signing_bytes(&s), "size wajib tertutup");

        let mut sig = base.clone();
        sig.signature = "deadbeef".into();
        assert_eq!(
            custody_signing_bytes(&base),
            custody_signing_bytes(&sig),
            "signature sendiri jelas tak boleh ikut ditandatangani"
        );
    }

    #[test]
    fn custody_id_menolak_traversal() {
        let dir = tmp_dir("traversal");
        let store = CustodyStore::new(dir).unwrap();
        assert!(store.meta_path("../../etc/passwd").is_none());
        assert!(store.bin_path("").is_none());
        assert!(store.part_path("g".repeat(64).as_str()).is_none(), "non-hex ditolak");

        let id = custody_id_of("s", "r", "b");
        assert!(is_hex64(&id));
        assert_eq!(id, custody_id_of("s", "r", "b"), "deterministik → sama di 3 penitip");
        assert_ne!(id, custody_id_of("s", "r2", "b"));
    }

    #[test]
    fn store_roundtrip_dan_sweep() {
        let store = CustodyStore::new(tmp_dir("sweep")).unwrap();
        let id_a = custody_id_of("s1", "r1", "b1");
        let id_b = custody_id_of("s1", "r2", "b2");
        seed(&store, &id_a, &entry_fixture("r1", 100, 1_000), 128);
        seed(&store, &id_b, &entry_fixture("r2", 200, 9_000), 128);

        assert_eq!(store.all().len(), 2);
        assert!(store.get(&id_a).is_some());
        assert_eq!(store.index_by_recipient().len(), 2);

        let n = store.sweep_expired(5_000, &inflight_of(&[]));
        assert_eq!(n, 1, "hanya yang kedaluwarsa yang disapu");
        assert!(store.get(&id_a).is_none());
        assert!(store.bin_path(&id_a).unwrap().exists() == false, ".bin ikut terhapus");
        assert!(store.get(&id_b).is_some());

        assert_eq!(
            store.sweep_expired(99_000, &inflight_of(&[id_b.clone()])),
            0,
            "in-flight tak boleh disapu"
        );
    }

    #[test]
    fn meta_tanpa_bin_diabaikan() {
        let store = CustodyStore::new(tmp_dir("orphan")).unwrap();
        let id = custody_id_of("s", "r", "b");
        store.commit(&id, &entry_fixture("r", 1, 9_999)).unwrap(); // tanpa .bin
        assert!(store.all().is_empty(), "meta tanpa byte = sisa gagal, harus diabaikan");
    }

    #[test]
    fn evict_melewati_part_dan_inflight() {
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

        // `.part` yang sedang ditulis IKUT dihitung sebagai beban disk.
        std::fs::write(store.part_path(&custody_id_of("s", "r4", "b4")).unwrap(), vec![0u8; 4096])
            .unwrap();
        assert!(store.total_disk_bytes() >= 16_384);

        store.evict_lru_until_under(9_000, &inflight_of(&[busy.clone()]));
        assert!(store.get(&busy).is_some(), "yang in-flight tak boleh diusir");
        assert!(store.get(&old).is_none(), "tertua diusir lebih dulu");
    }

    #[test]
    fn kuota_per_sender_dan_pair_terhitung() {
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

        assert_eq!(store.count_for_pair("s1", "r1"), 3, "entri lokal tak dihitung kuota tamu");
        assert_eq!(store.bytes_for_sender("s1"), 3_000);
        assert_eq!(store.count_for_pair("s1", "rX"), 0);
    }

    #[test]
    fn sweep_part_hanya_yang_tua() {
        let store = CustodyStore::new(tmp_dir("part")).unwrap();
        let id = custody_id_of("s", "r", "b");
        std::fs::write(store.part_path(&id).unwrap(), b"x").unwrap();
        assert_eq!(store.sweep_stale_parts(crate::util::now_ms(), 3_600_000), 0, "yang baru dibiarkan");
        assert_eq!(store.sweep_stale_parts(crate::util::now_ms() + 7_200_000, 3_600_000), 1);
    }

    #[test]
    fn pick_custodians_buang_self_dan_recipient_cap_3() {
        let contacts: Vec<String> = ["me", "rcpt", "a", "b", "c", "d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let picked = pick_custodians(&contacts, "me", "rcpt", MAX_CUSTODIANS);
        assert_eq!(picked, vec!["a", "b", "c"]);
        assert!(pick_custodians(&["me".into()], "me", "rcpt", 3).is_empty());
    }

    #[test]
    fn segel_metadata_tak_terbaca_penitip() {
        let (ka, kb) = shared_pair();
        let (sealed, nonce) = seal_meta(&ka, "hasil-usg-anak-pertama.jpg", "image/jpeg").unwrap();

        // Penitip memegang header apa adanya — nama file TIDAK boleh ada di dalamnya.
        let mut h = header_fixture();
        h.sealed = sealed;
        h.sealed_nonce = nonce;
        let wire = serde_json::to_vec(&h).unwrap();
        let wire_str = String::from_utf8_lossy(&wire);
        assert!(!wire_str.contains("usg"), "nama file bocor ke kabel penitip");
        assert!(!wire_str.contains("image/jpeg"), "mime bocor ke kabel penitip");

        // Penerima membukanya.
        let meta = open_meta(&kb, &h);
        assert_eq!(meta.name, "hasil-usg-anak-pertama.jpg");
        assert_eq!(meta.mime, "image/jpeg");

        // Kunci lain tak bisa membuka; dan metadata rusak TIDAK boleh menggagalkan file.
        let (kc, _) = shared_pair();
        assert_eq!(open_meta(&kc, &h).name, "", "kunci asing harus gagal, jatuh ke default");
    }

    #[test]
    fn segel_memotong_nama_dan_mime_kelewat_panjang() {
        let (ka, kb) = shared_pair();
        let (sealed, nonce) = seal_meta(&ka, &"n".repeat(5000), &"m".repeat(5000)).unwrap();
        let mut h = header_fixture();
        h.sealed = sealed;
        h.sealed_nonce = nonce;
        let meta = open_meta(&kb, &h);
        assert_eq!(meta.name.chars().count(), MAX_NAME_LEN);
        assert_eq!(meta.mime.chars().count(), MAX_MIME_LEN);
    }

    /// Dgn pemisah 0 di antara dua field BINER, penitip bisa membelah ulang
    /// `(sealed, sealed_nonce)` di posisi lain dan menghasilkan byte tanda tangan yang
    /// IDENTIK — segelnya lalu terlucuti (nonce tak sah → nama file penerima kosong) tanpa
    /// merusak tanda tangan. Panjang-prefix membuatnya mustahil.
    #[test]
    fn signing_bytes_tak_bisa_dibelah_ulang() {
        let mut a = header_fixture();
        a.sealed = "aabb".into();
        a.sealed_nonce = "ccdd".into();
        let mut b = header_fixture();
        b.sealed = "aabbcc".into(); // satu "byte" digeser dari nonce ke sealed
        b.sealed_nonce = "dd".into();
        assert_ne!(
            custody_signing_bytes(&a),
            custody_signing_bytes(&b),
            "pembelahan ulang segel WAJIB mengubah byte tanda tangan"
        );
    }

    #[test]
    fn issued_at_masa_depan_ditolak() {
        // Memanggil fungsi PRODUKSI yang dipakai kedua gerbang — bukan menyalin
        // predikatnya, yang akan tetap hijau walau gerbangnya dicabut.
        let now = 1_800_000_000_000i64;
        let ttl = MAX_CUSTODY_TTL_SECS;
        let ttl_ms = (ttl as i64) * 1000;
        assert!(custody_time_valid(now - 1000, ttl, now), "baru saja dibuat = sah");
        assert!(
            custody_time_valid(now + CLOCK_SKEW_MS - 1, ttl, now),
            "beda jam wajar masih ditoleransi"
        );
        assert!(
            !custody_time_valid(now + CLOCK_SKEW_MS + 1, ttl, now),
            "masa depan jauh HARUS ditolak — pengirim menandatangani headernya sendiri"
        );
        assert!(!custody_time_valid(now - ttl_ms - 1, ttl, now), "lebih tua dari TTL ditolak");
        assert!(!custody_time_valid(0, ttl, now), "issued_at kosong ditolak");
        // TTL yang diklaim melebihi plafon tetap dijepit ke plafon.
        assert!(
            !custody_time_valid(now - ttl_ms - 1, u64::MAX, now),
            "ttl_secs raksasa tak boleh memperpanjang umur titipan"
        );
    }

    #[test]
    fn backoff_berlaku_juga_untuk_penerima_terjangkau() {
        // Regresi yang dijaga: kalau backoff cuma diperiksa saat tak terjangkau, penerima
        // online yang terus menolak (mis. belum sync kontak pengirim) memonopoli jatah tick
        // SELAMANYA.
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
        // "aaa" & "bbb" baru saja gagal → keduanya sedang dalam masa tunggu.
        let backoff: HashMap<String, (i64, u32)> = [
            ("aaa".to_string(), (now + REACHABLE_BACKOFF_CAP_MS, 0u32)),
            ("bbb".to_string(), (now + REACHABLE_BACKOFF_CAP_MS, 0u32)),
        ]
        .into_iter()
        .collect();

        let got = deliverable_targets(&index, &reachable, &HashSet::new(), &backoff, now, 2);
        let names: Vec<&str> = got.iter().map(|c| c.recipient.as_str()).collect();
        assert_eq!(names, vec!["ccc"], "yang sedang backoff tak boleh memakan jatah tick");
    }

    #[test]
    fn reservasi_menutup_kuota_dari_koneksi_paralel() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        let cap = 100u64;
        // Dua stream serentak, masing-masing 60 byte: yang kedua HARUS ditolak walau
        // angka ter-commit masih 0 (inilah lubang yang ditutup).
        let g1 = ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap);
        assert!(g1.is_some());
        assert!(
            ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap).is_none(),
            "reservasi kedua harus ditolak"
        );
        drop(g1);
        assert!(
            ReservationGuard::try_reserve(&res, "s", 60, 0, 0, cap).is_some(),
            "sesudah guard dilepas, jatahnya kembali"
        );
    }

    /// Angka raksasa sebagai "anggap penuh" pernah MELOLOSKAN semuanya: di profil rilis
    /// `overflow-checks` mati, jadi `u64::MAX + bytes` membungkus jadi angka kecil yang
    /// lolos di bawah cap. Sabuk pengamannya `saturating_add` — sekarang diuji langsung.
    #[test]
    fn reservasi_tak_bisa_dilewati_lewat_luapan_aritmetika() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        assert!(
            ReservationGuard::try_reserve(&res, "s", 65 * 1024 * 1024, u64::MAX, 0, 2 << 30)
                .is_none(),
            "committed_total raksasa WAJIB menolak, bukan membungkus jadi lolos"
        );
        assert!(
            ReservationGuard::try_reserve(&res, "s", 65 * 1024 * 1024, 0, u64::MAX, 2 << 30)
                .is_none(),
            "committed per-pengirim raksasa WAJIB menolak"
        );
    }

    /// Penerima OFFLINE adalah satu-satunya alasan fitur ini ada. Kalau jatah tick habis
    /// dimakan penerima yang kebetulan online, titipan untuk yang offline bisa duduk
    /// berhari-hari lalu kedaluwarsa tanpa sekali pun dicoba.
    #[test]
    fn penerima_offline_selalu_kebagian_jatah() {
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
            "yang offline WAJIB dapat jatah tersisih, bukan diantre di belakang yang online"
        );
    }

    #[test]
    fn reservasi_hormati_kuota_per_pengirim() {
        let res = std::sync::Arc::new(std::sync::Mutex::new(CustodyReservations::default()));
        let big = MAX_CUSTODY_PER_SENDER_BYTES;
        assert!(
            ReservationGuard::try_reserve(&res, "s", 1, 0, big, u64::MAX).is_none(),
            "pengirim yang sudah mentok tak boleh dapat lagi"
        );
        assert!(
            ReservationGuard::try_reserve(&res, "lain", 1, 0, 0, u64::MAX).is_some(),
            "pengirim lain tak ikut kena"
        );
    }

    #[test]
    fn rotasi_mencegah_satu_titipan_memblokir_sisanya() {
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

        // Tick-tick berurutan (90 dtk) harus menyentuh titipan yang BERBEDA, bukan selalu
        // entries[0] — kalau tidak, satu titipan yang terus dijawab BUSY memblokir sisanya
        // sampai TTL 7 hari.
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
        assert_eq!(picked.len(), 3, "tiga tick berturut harus menyentuh tiga titipan berbeda");
    }

    #[test]
    fn backoff_naik_lalu_mentok() {
        assert_eq!(backoff_delay_ms(0), 60_000);
        assert_eq!(backoff_delay_ms(1), 120_000);
        assert_eq!(backoff_delay_ms(30), 6 * 3600 * 1000, "mentok 6 jam, tak meledak");
    }

    #[test]
    fn deliverable_targets_hormati_backoff_dan_dead() {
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
        assert_eq!(names, vec!["online", "unknown"], "dead & cooling dilewati; absen = tetap dicoba");

        // Sesudah jendela backoff lewat, `cooling` boleh dicoba lagi.
        let got2 = deliverable_targets(&index, &reachable, &dead, &backoff, 6_000, 10);
        assert_eq!(got2.len(), 3);
        assert_eq!(got2[0].recipient, "online", "yang terjangkau didahulukan");

        // Cap dihormati.
        assert_eq!(deliverable_targets(&index, &reachable, &dead, &backoff, 6_000, 1).len(), 1);
    }
}
