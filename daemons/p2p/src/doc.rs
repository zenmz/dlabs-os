//! Pipa `doc` — shared state CRDT-LWW opaque (Automerge, key→string opaque flat-scalar).
//! Kernel tak mengasumsikan bentuk value; wire live = bytes automerge full-snapshot
//! (bukan `{key,value,op}`). Catch-up via `merge_sync`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use automerge::{
    sync::{self, SyncDoc},
    transaction::Transactable,
    AutoCommit, ReadDoc, ScalarValue, Value, ROOT,
};
use axum::{
    extract::{Query, State},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use serde_json::json;
use tracing::warn;

use crate::crypto::{decrypt, derive_shared_key, encrypt};
use crate::fabric::ensure_subscribed;
use crate::state::{Node, TopicMode};
use crate::util::{atomic_write, bad_request, emit, from_hex, to_hex};

/// Penanda value doc terenkripsi (WS-E-P1). Plaintext JSON tak pernah diawali `\x01`, jadi
/// aman membedakan value terenkripsi vs plaintext (backward-compat + campur saat migrasi).
/// Format: `\x01dlenc1:{hex(nonce)}:{hex(ciphertext)}`.
const ENC_PREFIX: &str = "\u{1}dlenc1:";

#[cfg(test)]
mod wire_tests {
    use super::DocStore;
    use crate::fabric::GOSSIP_PAYLOAD_LIMIT;

    /// Kenapa penjagaan ukuran di `write_and_broadcast` bukan kasus pinggiran.
    ///
    /// Wire doc = SNAPSHOT PENUH tiap put, bukan delta. Test ini memakukan berapa pesan
    /// percakapan biasa yang dibutuhkan sampai snapshotnya melewati batas frame gossip.
    ///
    /// Terukur: ~466 pesan pendek ber-teks bervariasi. Jadi ini BUKAN "beberapa
    /// puluh pesan" — Automerge mengompresi jauh lebih baik dari dugaan awal — tapi juga
    /// bukan kasus pinggiran: percakapan sehari-hari sampai ke sana dalam hitungan minggu,
    /// dan sesudah itu TIAP put berikutnya memutus koneksi gossip ke lawan bicara.
    /// (Jalur feed jauh lebih cepat menabraknya: MAX_FEED_PAYLOAD 400 KB melewati batas
    /// pada publikasi PERTAMA.)
    ///
    /// Kalau suatu saat wire-nya diganti delta, test ini yang akan gagal lebih dulu dan
    /// memaksa angkanya ditinjau ulang.
    #[test]
    fn percakapan_biasa_melewati_batas_frame_gossip() {
        let path = std::env::temp_dir().join(format!("p2pd-wire-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("bikin store");

        let mut lewat_pada = 0usize;
        for i in 1..=2000usize {
            // Teksnya WAJIB bervariasi. Dgn kalimat yang identik berulang, Automerge
            // mengompresinya nyaris habis — 500 pesan pun tak sampai 3,5 KB — dan test
            // yang memakai teks seragam akan menyimpulkan cacatnya tak ada.
            store
                .put(
                    &format!("msg:{i:04}"),
                    &format!(
                        r#"{{"text":"pesan ke-{i} {}","ts":{}}}"#,
                        "abcdefghij".repeat(1 + i % 5),
                        1_755_000_000u64 + i as u64
                    ),
                )
                .expect("put");
            if store.save_bytes().len() >= GOSSIP_PAYLOAD_LIMIT {
                lewat_pada = i;
                break;
            }
        }
        let ukuran = store.save_bytes().len();
        let _ = std::fs::remove_file(&path);

        assert!(
            lewat_pada > 0,
            "2000 pesan belum melewati batas (snapshot {ukuran} byte) — asumsi test perlu ditinjau"
        );
        assert!(
            lewat_pada <= 1000,
            "percakapan melewati batas frame gossip baru di pesan ke-{lewat_pada} \
             (angka acuan: 466); kalau angkanya melonjak sebesar ini, penjagaan ukuran \
             berubah jadi kasus pinggiran dan alasannya harus ditulis ulang"
        );
    }

    /// Byte yang dikembalikan untuk disiarkan == byte yang benar-benar mendarat di disk.
    ///
    /// BATAS JUJUR: test ini TIDAK bisa membuktikan jalur tulis cuma menserialisasi sekali —
    /// `AutoCommit::save()` deterministik, jadi memanggilnya dua kali tetap menghasilkan byte
    /// identik dan test ini tetap hijau. Penghematannya (satu serialisasi, bukan dua) diukur
    /// dari waktu tembok di harness, bukan dari sini.
    ///
    /// Yang DIJAGA di sini adalah invarian yang tersisa: apa pun yang dikembalikan
    /// `save_returning_bytes` untuk disiarkan harus sama persis dengan isi berkas. Kalau
    /// keduanya sempat menyimpang — tulis separuh, tulis sebelum mutasi, kembalikan buffer
    /// lain — peer menerima dokumen yang tak pernah ada di disk kita, dan tak ada error apa
    /// pun yang muncul.
    #[test]
    fn byte_yang_ditulis_sama_dengan_byte_yang_disiarkan() {
        let path = std::env::temp_dir().join(format!("p2pd-save1-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("bikin store");
        for i in 0..50 {
            store.put(&format!("msg:{i}"), &format!(r#"{{"text":"halo {i}"}}"#)).expect("put");
        }

        let disiarkan = store.save_returning_bytes().expect("save");
        let di_disk = std::fs::read(&path).expect("baca berkas");
        let _ = std::fs::remove_file(&path);

        assert!(!disiarkan.is_empty(), "snapshot kosong — test tak menguji apa pun");
        assert_eq!(disiarkan, di_disk, "byte kabel dan byte disk berbeda generasi");
    }

    /// `key_count()` menghitung hal yang sama dengan `entries()`, tanpa membaca value.
    ///
    /// `GET /docs` cuma butuh angka — memanggil `entries()` penuh (clone tiap value
    /// jadi String) untuk SETIAP doc itu kerja yang tak perlu. Kalau kelak `key_count` menyimpang dari `entries()` —
    /// mis. karena satu melewatkan value non-string dan satunya tidak — percakapan bisa hilang
    /// atau muncul palsu di sidebar tanpa error.
    #[test]
    fn key_count_sepakat_dengan_entries() {
        let path = std::env::temp_dir().join(format!("p2pd-count-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("bikin store");
        assert_eq!(store.key_count(), 0, "doc baru harus nol");
        for i in 0..37 {
            store.put(&format!("k{i}"), "v").expect("put");
        }
        store.delete("k0").expect("delete");
        let lewat_entries = store.entries().expect("entries").len();
        let lewat_count = store.key_count();
        let _ = std::fs::remove_file(&path);

        assert_eq!(lewat_count, 36);
        assert_eq!(lewat_count, lewat_entries);
    }

    /// MEMUAT sebuah doc tidak boleh MEMBUAT berkasnya.
    ///
    /// Ini penjaga untuk cacat yang mula-mula terbaca seperti flake. Kalau `load_or_create`
    /// memanggil `save()`, sekadar membaca topic yang tak pernah ada —
    /// `GET /docs/entries?topic=<apa saja>` lewat `get_or_load` — meninggalkan berkas
    /// `.automerge` kosong. Akibatnya baru muncul di boot BERIKUTNYA:
    /// `resubscribe_missing_topics` men-scan direktori itu, berlangganan gossip untuk topic
    /// yang tak pernah sengaja di-join, lalu catch-up mengisinya dari peer. Untuk topic yang
    /// baru dilupakan lewat `/docs/forget`, itu berarti riwayat yang sudah dihapus hidup
    /// kembali sesudah restart — tanpa satu pun galat, dan hanya kadang-kadang, tergantung
    /// apakah catch-up sempat selesai sebelum diperiksa.
    #[test]
    fn memuat_doc_tak_membuat_berkasnya() {
        let path = std::env::temp_dir().join(format!("p2pd-nofile-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let mut store = DocStore::load_or_create(&path).expect("muat");
        assert!(store.entries().expect("entries").is_empty());
        assert!(
            !path.exists(),
            "membaca doc yang tak ada meninggalkan berkas — resubscribe-dari-disk akan menghidupkannya"
        );

        // Tulis sungguhan tetap membuat berkasnya.
        store.put("k", "v").expect("put");
        store.save().expect("save");
        let ada = path.exists();
        let _ = std::fs::remove_file(&path);
        assert!(ada, "tulis sungguhan HARUS membuat berkasnya");
    }

    /// GERBANG desain "sentinel aditif".
    ///
    /// Rencana colek-lalu-tarik menyiarkan pesan sentinel mungil di topic yang SAMA dengan
    /// muatan doc. Peer versi lama akan menerimanya dan mencoba me-merge-nya sebagai
    /// snapshot automerge. Seluruh premis "tak perlu naik versi ALPN" bergantung pada satu
    /// fakta yang belum pernah dibuktikan: bahwa merge yang gagal TIDAK meninggalkan
    /// perubahan separuh jadi di doc penerima.
    ///
    /// Kalau test ini MERAH, rencana aditif batal dan sentinel wajib pindah ke ALPN sendiri
    /// (preseden `contacts.rs` `/1`).
    #[test]
    fn merge_gagal_tak_menerapkan_perubahan_parsial() {
        let path = std::env::temp_dir().join(format!("p2pd-gate-{}.automerge", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = DocStore::load_or_create(&path).expect("bikin store");
        for i in 1..=20 {
            store
                .put(&format!("k{i}"), &format!(r#"{{"v":{i}}}"#))
                .expect("put");
        }
        let entries_awal = store.entries().expect("entries");
        let heads_awal = store.heads_hex();
        let snapshot_awal = store.save_bytes();

        // (a) sentinel: byte pertama 'D', bukan magic chunk automerge (0x85 0x6f 0x4a 0x83).
        let sentinel = b"DLSENT1\n{\"v\":1,\"m\":\"doc\",\"t\":\"aa\",\"f\":\"bb\",\"g\":\"cc\",\"ts\":1}";
        assert!(store.merge(sentinel).is_err(), "sentinel harus ditolak sbg snapshot");
        assert_eq!(store.entries().expect("entries"), entries_awal, "isi doc tak boleh berubah");
        assert_eq!(store.heads_hex(), heads_awal, "heads tak boleh berubah");

        // (b) kasus yang jauh lebih ganas: chunk automerge SAH yang dipotong separuh —
        // header & magic-nya benar, jadi kalau ada jalur apply-lalu-gagal, ia lewat sini.
        let separuh = &snapshot_awal[..snapshot_awal.len() / 2];
        assert!(store.merge(separuh).is_err(), "snapshot terpotong harus ditolak");
        assert_eq!(store.entries().expect("entries"), entries_awal, "isi doc tak boleh berubah");
        assert_eq!(store.heads_hex(), heads_awal, "heads tak boleh berubah");

        // (c) dan sesudah dua kegagalan itu, doc-nya masih hidup & bisa dipakai normal.
        store.put("k21", r#"{"v":21}"#).expect("put sesudah merge gagal");
        assert_eq!(store.entries().expect("entries").len(), entries_awal.len() + 1);

        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod enc_tests {
    use super::{dec_value, enc_value, ENC_PREFIX};

    #[test]
    fn encrypt_decrypt_roundtrip_and_plaintext_passthrough() {
        let key = [7u8; 32];
        let plain = r#"{"text":"rahasia halo"}"#;
        let stored = enc_value(&[key], plain);
        assert!(stored.starts_with(ENC_PREFIX), "harus bertanda enkripsi");
        assert_ne!(stored, plain, "tersimpan harus ciphertext, bukan plaintext");
        assert_eq!(dec_value(&[key], &stored), plain, "roundtrip harus balik ke plaintext");
        // Tanpa kunci: value plaintext lewat apa adanya (backward-compat).
        assert_eq!(enc_value(&[], plain), plain);
        assert_eq!(dec_value(&[], plain), plain);
        // Bertanda tapi kunci salah → kembalikan apa adanya (tak crash, self-heal).
        assert_eq!(dec_value(&[[9u8; 32]], &stored), stored);
    }

    /// Inti dukungan rotasi kunci grup: satu doc memuat pesan dari BEBERAPA epoch sekaligus.
    #[test]
    fn kunci_lama_tetap_membuka_riwayat_sesudah_rotasi() {
        let lama = [1u8; 32];
        let baru = [2u8; 32];
        let sebelum_rotasi = enc_value(&[lama], "pesan lama");

        // Sesudah rotasi daftar kuncinya jadi [baru, lama] — terbaru di depan.
        let daftar = [baru, lama];
        let sesudah_rotasi = enc_value(&daftar, "pesan baru");

        assert_eq!(dec_value(&daftar, &sebelum_rotasi), "pesan lama", "riwayat wajib selamat");
        assert_eq!(dec_value(&daftar, &sesudah_rotasi), "pesan baru");

        // Anggota yang dikeluarkan cuma pegang kunci lama: pesan baru TIDAK boleh terbuka.
        assert_eq!(dec_value(&[lama], &sesudah_rotasi), sesudah_rotasi);
        // Dan pesan baru memang dienkripsi dengan kunci terdepan, bukan yang mana saja.
        assert_eq!(dec_value(&[baru], &sesudah_rotasi), "pesan baru");
    }
}

/// Enkripsi value dengan kunci TERBARU topik (elemen pertama); daftar kosong = plaintext
/// apa adanya (backward-compat topik tanpa kunci).
fn enc_value(keys: &[[u8; 32]], value: &str) -> String {
    match keys.first() {
        Some(k) => {
            let (ct, nonce) = encrypt(k, value.as_bytes());
            format!("{ENC_PREFIX}{}:{}", to_hex(&nonce), to_hex(&ct))
        }
        None => value.to_string(),
    }
}

/// Dekripsi value bertanda dengan kunci MANA PUN yang dimiliki topik ini; value plaintext
/// dikembalikan apa adanya. Bertanda tapi tak ada kunci yang cocok (belum didaftarkan/rusak)
/// → kembalikan apa adanya (konsumen lihat marker, bukan crash) — self-heal begitu FE
/// mendaftarkan kuncinya lalu membaca ulang.
///
/// **Kenapa mencoba SEMUA kunci, bukan cuma yang terbaru.** Grup DChat merotasi kuncinya saat
/// anggota dikeluarkan: pesan sesudah rotasi memakai kunci baru, pesan sebelumnya tetap
/// tersimpan dengan kunci lama DI DOC YANG SAMA (CRDT tak menulis ulang riwayat). Kalau di sini
/// hanya kunci terbaru yang dicoba, satu rotasi mengubah seluruh percakapan lama jadi deretan
/// `dlenc1:…` di layar semua anggota — termasuk yang tak diapa-apakan. Urutan daftar (terbaru di
/// depan) membuat jalur yang lazim tetap sekali coba.
fn dec_value(keys: &[[u8; 32]], stored: &str) -> String {
    let Some(rest) = stored.strip_prefix(ENC_PREFIX) else {
        return stored.to_string();
    };
    if let Some((nh, ch)) = rest.split_once(':') {
        if let (Some(nonce), Some(ct)) = (from_hex(nh), from_hex(ch)) {
            for k in keys {
                if let Some(pt) = decrypt(k, &ct, &nonce) {
                    return String::from_utf8_lossy(&pt).to_string();
                }
            }
        }
    }
    stored.to_string()
}

pub(crate) struct DocStore {
    doc: AutoCommit,
    path: PathBuf,
}

impl DocStore {
    /// Muat dari disk, atau bikin dokumen KOSONG di memori kalau berkasnya belum ada.
    ///
    /// Sengaja TIDAK menulis apa pun. Kalau di sini memanggil `save()`, sekadar MEMBACA topic
    /// yang tak pernah ada — `GET /docs/entries?topic=<apa saja>` —
    /// meninggalkan berkas `{topic}.automerge` kosong di disk. Akibatnya baru muncul di boot
    /// BERIKUTNYA: `resubscribe_missing_topics` men-scan direktori itu, menemukan berkas
    /// tersebut, dan berlangganan gossip untuk topic yang tak pernah sengaja di-join —
    /// lalu catch-up mengisinya. Untuk topic yang baru saja dilupakan lewat `/docs/forget`,
    /// itu berarti riwayat yang sudah dihapus HIDUP KEMBALI sesudah restart, dan tak ada satu
    /// pun galat yang muncul. Ini bisa terbaca seperti flake karena bergantung pada apakah
    /// catch-up sempat selesai sebelum restart berikutnya.
    ///
    /// Pemanggil yang MEMANG ingin berkasnya ada walau isinya kosong (`join_doc`, demi
    /// resubscribe-dari-disk) memanggil `save()` sendiri, terang-terangan.
    pub(crate) fn load_or_create(path: &Path) -> Result<Self> {
        let doc = if path.exists() {
            let bytes = std::fs::read(path).with_context(|| format!("baca doc store {path:?}"))?;
            AutoCommit::load(&bytes).context("parse dokumen automerge")?
        } else {
            AutoCommit::new()
        };
        Ok(DocStore {
            doc,
            path: path.to_path_buf(),
        })
    }

    pub(crate) fn put(&mut self, key: &str, value_json: &str) -> Result<()> {
        self.doc.put(&ROOT, key, value_json)?;
        Ok(())
    }

    pub(crate) fn delete(&mut self, key: &str) -> Result<()> {
        self.doc.delete(&ROOT, key)?;
        Ok(())
    }

    /// Satu entri string; `None` bila tak ada atau bukan string.
    pub(crate) fn get(&mut self, key: &str) -> Result<Option<String>> {
        Ok(match self.doc.get(&ROOT, key)? {
            Some((Value::Scalar(s), _)) => match s.as_ref() {
                ScalarValue::Str(s) => Some(s.to_string()),
                _ => None,
            },
            _ => None,
        })
    }

    /// Semua entri (key→value string), terurut by key. Skip value non-string.
    pub(crate) fn entries(&mut self) -> Result<Vec<(String, String)>> {
        let keys: Vec<String> = self.doc.keys(&ROOT).collect();
        let mut out = Vec::with_capacity(keys.len());
        for key in keys {
            let value = match self.doc.get(&ROOT, &key)? {
                Some((Value::Scalar(s), _)) => match s.as_ref() {
                    ScalarValue::Str(s) => s.to_string(),
                    _ => continue,
                },
                _ => continue,
            };
            out.push((key, value));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        self.save_returning_bytes()?;
        Ok(())
    }

    /// Simpan ke disk DAN kembalikan byte yang persis itu juga.
    ///
    /// Kenapa terpisah: memanggil `save()` lalu `save_bytes()` sebagai dua langkah membuat
    /// keduanya masing-masing memanggil `AutoCommit::save()` — dua serialisasi Automerge PENUH
    /// untuk satu `put`. Wire doc memang snapshot penuh (bukan delta), jadi biayanya sudah O(n)
    /// per operasi; menserialisasi dua kali menjadikannya 2×O(n) tanpa satu pun bit tambahan
    /// yang berguna — cukup untuk membuat peer yang sering di-put menyentuh CPU jauh di atas
    /// peer yang idle. Byte yang ditulis dan byte yang disiarkan wajib berasal
    /// dari serialisasi yang SAMA — kalau tidak, disk dan kabel bisa membawa generasi berbeda.
    pub(crate) fn save_returning_bytes(&mut self) -> Result<Vec<u8>> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let bytes = self.doc.save();
        atomic_write(&self.path, &bytes)
            .with_context(|| format!("tulis doc store {:?}", self.path))?;
        Ok(bytes)
    }

    /// Jumlah key TANPA membaca satu pun value.
    ///
    /// `entries()` meng-clone tiap value jadi `String`; memakainya cuma untuk tahu berapa
    /// banyak key berarti membayar seluruh isi dokumen untuk sebuah angka. `GET /docs`
    /// melakukan itu untuk SETIAP doc, dan itu dipanggil saat boot browser.
    pub(crate) fn key_count(&mut self) -> usize {
        self.doc.keys(&ROOT).count()
    }

    pub(crate) fn save_bytes(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    /// Sidik jari isi doc — dipakai test gerbang untuk membuktikan sebuah merge yang gagal
    /// benar-benar TAK menyentuh apa pun (heads saja tak cukup: ia tak menangkap perubahan
    /// yang di-apply tanpa commit baru).
    #[cfg(test)]
    pub(crate) fn heads_hex(&mut self) -> String {
        self.doc
            .get_heads()
            .iter()
            .map(|h| h.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(crate) fn merge(&mut self, other_bytes: &[u8]) -> Result<()> {
        let mut other = AutoCommit::load(other_bytes).context("parse automerge lain")?;
        self.doc.merge(&mut other).context("merge automerge")?;
        Ok(())
    }

    /// Protokol sync incremental Automerge (digest-first). Hasilkan pesan berikutnya untuk
    /// peer yang diwakili `st` (mula-mula heads/bloom kecil → lalu hanya DELTA yang peer
    /// kurang). `None` = tak ada lagi yang perlu dikirim (konvergen / nunggu ACK). Bytes
    /// ter-encode siap kirim di wire. Ini pengganti `save_bytes()` full-snapshot 14KB.
    pub(crate) fn sync_generate(&mut self, st: &mut sync::State) -> Option<Vec<u8>> {
        self.doc.sync().generate_sync_message(st).map(|m| m.encode())
    }

    /// Terima satu pesan sync dari peer & apply. Return `true` kalau ada perubahan nyata
    /// ter-apply (heads berubah) — dipakai memutuskan `save()` + emit event `contacts`.
    pub(crate) fn sync_receive(&mut self, st: &mut sync::State, bytes: &[u8]) -> Result<bool> {
        let msg = sync::Message::decode(bytes).context("decode pesan sync automerge")?;
        let before = self.doc.get_heads();
        self.doc
            .sync()
            .receive_sync_message(st, msg)
            .context("apply pesan sync automerge")?;
        Ok(self.doc.get_heads() != before)
    }
}

fn doc_path(dir: &Path, topic: &str) -> PathBuf {
    dir.join(format!("{topic}.automerge"))
}

/// Ambil store dari map (lazy-load dari disk kalau belum). `topic` sudah divalidasi hex.
pub(crate) fn get_or_load<'a>(
    map: &'a mut HashMap<String, DocStore>,
    dir: &Path,
    topic: &str,
) -> Result<&'a mut DocStore> {
    if !map.contains_key(topic) {
        let store = DocStore::load_or_create(&doc_path(dir, topic))?;
        map.insert(topic.to_string(), store);
    }
    Ok(map.get_mut(topic).expect("baru diinsert"))
}

/// Merge snapshot masuk → simpan → emit `change` utk key yang baru/berubah. Dipakai
/// reader gossip (MergeDoc) & `merge_sync` catch-up.
pub(crate) async fn merge_and_emit(
    node: &Node,
    topic: &str,
    snapshot: &[u8],
    topic_keys: &[[u8; 32]],
) -> Result<()> {
    let events = &node.events;
    // Gerbang lupa. `MergeSyncProto` sudah menolak topic yang tak di-subscribe, tapi
    // pemeriksaan itu terjadi SEBELUM merge mengambil kunci `docs` — jadi ada celah sempit di
    // mana `POST /docs/forget` selesai persis di antara keduanya, dan merge yang sudah
    // terlanjur lolos akan MEMBUAT ULANG berkas doc yang baru saja dihapus. Gejalanya:
    // percakapan yang sudah dihapus muncul lagi, kadang-kadang, tanpa error apa pun. Gerbang
    // ini diambil di dalam kunci `docs` yang sama dengan `forget`, jadi urutannya pasti.
    let mut map = node.docs.lock().await;
    if node.forgotten.lock().await.contains(topic) {
        anyhow::bail!("topic sedang dilupakan — merge ditolak");
    }
    let store = get_or_load(&mut map, &node.docs_dir, topic)?;
    let before: HashMap<String, String> = store.entries()?.into_iter().collect();
    store.merge(snapshot)?;
    store.save()?;
    let after = store.entries()?;
    for (key, value) in &after {
        if before.get(key) != Some(value) {
            // Emit PLAINTEXT (dekripsi bila value bertanda) — value tersimpan = ciphertext.
            emit(events, json!({ "type": "change", "topic": topic, "key": key, "value": dec_value(topic_keys, value) }));
        }
    }
    for key in before.keys() {
        if !after.iter().any(|(k, _)| k == key) {
            emit(events, json!({ "type": "change", "topic": topic, "key": key, "value": null }));
        }
    }
    Ok(())
}

// --- HTTP -------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct JoinDocReq {
    topic: String,
    #[serde(default)]
    members: Vec<String>,
}

pub(crate) async fn join_doc(State(node): State<Node>, Json(req): Json<JoinDocReq>) -> impl IntoResponse {
    // Gerbang lupa dicabut SEBELUM `ensure_subscribed`, bukan sesudahnya. `ensure_subscribed`
    // menjalankan catch-up proaktif di dalamnya, dan kalau gerbangnya masih terpasang saat itu,
    // snapshot balasan catch-up ditolak `merge_and_emit` — untuk alur nyata "hapus kontak →
    // kontak itu menyapa lagi → ensureJoined", riwayatnya baru muncul di pemicu berikutnya.
    //
    // Yang menutup balapan dengan `forget` bukan posisinya di sini, melainkan bahwa pencabutan
    // itu terjadi DI DALAM kunci `docs` — kunci yang sama dengan yang dipegang `forget`.
    {
        let mut map = node.docs.lock().await;
        unforget_terkunci(&node, &mut map, &req.topic).await;
    }
    let bootstrap: Vec<EndpointId> = req.members.iter().filter_map(|m| m.parse().ok()).collect();
    if let Err(e) = ensure_subscribed(&node, &req.topic, TopicMode::MergeDoc, bootstrap.clone()).await {
        return bad_request(&e.to_string());
    }

    // Buat file `.automerge` topic ini SEKARANG (walau belum ada pesan) supaya
    // `resubscribe_missing_topics` (tasks.rs, scan *.automerge) menemukannya setelah
    // daemon restart. Tanpa ini, grup yang sudah di-join tapi belum menerima apa pun tak
    // pernah di-resubscribe pasca-restart → "grup tak pernah sampai" (WS-B).
    // `save()` di sini WAJIB eksplisit: `load_or_create` sengaja tak menulis apa pun (lihat
    // docblocknya — menulis saat memuat membuat sekadar MEMBACA topic menghidupkannya lagi).
    {
        let mut map = node.docs.lock().await;
        // Gerbangnya dicabut DUA KALI, dan yang kedua ini bukan kelebihan. Pencabutan pertama
        // (sebelum `ensure_subscribed`) ada supaya catch-up proaktif di dalamnya tak ditolak
        // gerbang sendiri. Tapi `ensure_subscribed` menahan `await` yang panjang — subscribe
        // gossip + catch-up — dan `POST /docs/forget` untuk topic yang sama bisa mendarat
        // persis di jendela itu: gerbang terpasang lagi, sementara join lanjut memasang
        // langganan dan membuat berkasnya. Hasilnya percakapan yang TAMPAK tergabung tapi
        // menolak setiap snapshot yang masuk, seumur sesi — karena `join_doc` membalas
        // `{"ok":true}`, FE mencatatnya di set `joined` dan tak pernah men-join ulang.
        // Pencabutan kedua ini idempoten dan menutup arah itu.
        unforget_terkunci(&node, &mut map, &req.topic).await;
        match get_or_load(&mut map, &node.docs_dir, &req.topic).and_then(|s| s.save()) {
            Ok(()) => {}
            Err(e) => return bad_request(&e.to_string()),
        }
    }

    // Catch-up PROAKTIF ke anggota yang SUDAH online — jangan hanya reaktif ke NeighborUp
    // (bisa sudah lewat sebelum reader topic ini spawn, mis. peer sudah connect di topic
    // lain). Dibatasi ke yang ada di `online_peers` supaya tak dial peer offline (hindari
    // storm timeout saat joinAllKnown di boot). Reuse merge_sync::sync_with_peer.
    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    for peer in bootstrap {
        if !online.contains(&peer.to_string()) {
            continue;
        }
        let n = node.clone();
        let tp = req.topic.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::merge_sync::sync_with_peer(&n, &tp, peer).await {
                warn!(topic = %tp, peer = %peer, error = %e, "catch-up proaktif join gagal");
            }
        });
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocPutReq {
    topic: String,
    key: String,
    value: String,
}

/// `POST /docs/put` — satu key. Pembungkus tipis di atas `put_entries` supaya tak ada dua
/// jalur tulis yang bisa menyimpang diam-diam (enkripsi, urutan emit, penjagaan ukuran).
pub(crate) async fn doc_put(State(node): State<Node>, Json(req): Json<DocPutReq>) -> impl IntoResponse {
    put_entries(
        &node,
        &req.topic,
        vec![DocEntry {
            key: req.key,
            value: req.value,
        }],
    )
    .await
}

#[derive(Deserialize)]
pub(crate) struct DocEntry {
    key: String,
    value: String,
}

#[derive(Deserialize)]
pub(crate) struct DocPutManyReq {
    topic: String,
    entries: Vec<DocEntry>,
}

/// Batas jumlah key per panggilan batch.
///
/// Angkanya ditentukan oleh BUS EVENT, bukan oleh biaya menulis. `put_entries` memancarkan satu
/// event `change` per key dalam loop tanpa satu pun `await`, jadi task SSE tak mungkin
/// terjadwal selama burst berlangsung — dan bus `node.events` cuma `broadcast::channel(512)`.
/// Batas 500 (angka pertama yang dipilih) berarti satu panggilan bisa melahap nyaris seluruh
/// kapasitas bus sekaligus: pelanggan `/events` yang kebetulan punya belasan event belum
/// terbaca langsung kena `Lagged` dan kehilangan SELURUH burst. Dan itu tak bisa dipulihkan —
/// penangan `lagged` di FE cuma menarik ulang presence & pin_status, tak ada apa pun untuk
/// `change`, jadi pesannya hilang dari thread yang sedang terbuka sampai user memilih ulang
/// percakapannya.
/// 100 menyisakan margin lebar terhadap 512. Alasan kedua tetap berlaku: satu permintaan tak
/// boleh menahan `node.docs` (satu mutex untuk SELURUH doc) berlama-lama.
const MAX_PUT_MANY: usize = 100;

/// `POST /docs/put_many` — banyak key, SATU simpan + SATU broadcast.
///
/// Wire doc adalah snapshot PENUH per tulis, jadi menulis N key lewat N panggilan `/docs/put`
/// berarti N serialisasi dokumen yang tiap kali makin besar — kuadratik terhadap N. Jalur ini
/// menutup kelas itu: mutasinya ditumpuk di dalam satu `write_and_broadcast`.
pub(crate) async fn doc_put_many(
    State(node): State<Node>,
    Json(req): Json<DocPutManyReq>,
) -> impl IntoResponse {
    if req.entries.len() > MAX_PUT_MANY {
        return bad_request(&format!(
            "terlalu banyak entri: {} (batas {MAX_PUT_MANY})",
            req.entries.len()
        ));
    }
    put_entries(&node, &req.topic, req.entries).await
}

async fn put_entries(node: &Node, topic: &str, entries: Vec<DocEntry>) -> axum::response::Response {
    if entries.is_empty() {
        return bad_request("entries kosong");
    }
    // Enkripsi value sebelum simpan+broadcast bila topik ber-kunci (WS-E-P1). Gossip snapshot
    // otomatis membawa ciphertext → isi chat tak plaintext di kabel.
    let topic_keys = node.keys_for_topic(topic).await;
    let stored: Vec<(String, String)> = entries
        .iter()
        .map(|e| (e.key.clone(), enc_value(&topic_keys, &e.value)))
        .collect();
    let hasil = write_and_broadcast(node, topic, |store| {
        for (key, value) in &stored {
            store.put(key, value)?;
        }
        Ok(())
    })
    .await;
    // (Pembuangan store yang setengah termutasi ditangani `write_and_broadcast` DI DALAM
    // kuncinya — lihat komentar di sana.)
    match hasil {
        Ok(disiarkan) => {
            // Emit PLAINTEXT ke SSE lokal (browser node ini) — ciphertext hanya utk disk+wire.
            // Satu event per key: konsumen (DChat) merutekan by prefix key, jadi menggabungkan
            // keduanya jadi satu event akan memaksa tiap konsumen tahu bentuk batch.
            for e in &entries {
                emit(
                    &node.events,
                    json!({ "type": "change", "topic": topic, "key": e.key, "value": e.value }),
                );
            }
            // `disiarkan:false` = tersimpan lokal tapi belum menyeberang (topic tak
            // tersubscribe). Kernel tetap buta domain — ia cuma melaporkan faktanya; FE yang
            // memutuskan apakah centang "terkirim" pantas ditampilkan.
            Json(json!({ "ok": true, "written": entries.len(), "disiarkan": disiarkan })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct DocForgetReq {
    topic: String,
}

/// Cabut gerbang lupa untuk satu topic, SELAGI kunci `docs` sudah dipegang pemanggil.
///
/// Menerima `&mut HashMap` yang sedang terkunci itu bukan hiasan tipe — ia memaksa pemanggil
/// membuktikan bahwa ia memegang `node.docs`. Versi pertama mencabut gerbang di luar kunci,
/// dan itu bisa membatalkan `forget` yang sedang berjalan: tulis lokal mencabut gerbang,
/// `forget` lalu menghapus berkas & mencabut langganan, dan barulah tulis itu mendapat kunci
/// dan MEMBUAT ULANG berkasnya — tanpa gerbang, jadi tick gossip-health berikutnya
/// (`resubscribe_missing_topics`) berlangganan lagi dan catch-up mengembalikan riwayat PENUH,
/// tanpa perlu restart, sementara jawaban forget tetap `{"ok":true}`.
async fn unforget_terkunci(node: &Node, _map: &mut HashMap<String, DocStore>, topic: &str) {
    let mut set = node.forgotten.lock().await;
    if !set.is_empty() {
        set.remove(topic);
    }
}

/// `POST /docs/forget` — lupakan SATU topic doc di node ini.
///
/// Bukan "hapus untuk semua orang": ini murni lokal. Peer lain tetap memegang salinannya, dan
/// itu memang satu-satunya semantik yang jujur di jaringan tanpa server — tak ada pihak yang
/// berwenang memerintahkan penghapusan di mesin orang lain.
///
/// Ada karena `/docs/delete` hanya bisa satu kunci, sementara yang dibutuhkan "hapus kontak
/// beserta riwayatnya". Menempuhnya lewat `/docs/delete` berarti ribuan panggilan, dan tiap
/// panggilan menyimpan + menyiarkan snapshot Automerge PENUH.
///
/// Empat langkah, dan MELEWATKAN SALAH SATU berarti docnya lahir kembali tanpa satu pun error:
/// 1. tandai `forgotten` (gerbang untuk merge yang sudah terlanjur di jalan),
/// 2. buang store dari memori + hapus berkas `.automerge` — ini juga yang mencegah
///    `resubscribe_docs_from_disk` memanggilnya kembali saat boot berikutnya,
/// 3. cabut langganan gossip DAN batalkan task readernya (sender saja tak cukup),
/// 4. lupakan kunci topiknya.
///
/// Yang TIDAK ikut terhapus: byte blob. Blob beralamat-isi dan bisa dirujuk percakapan lain —
/// menghapusnya di sini akan mengosongkan foto di thread yang tak bersalah. TTL + kuota LRU
/// custody yang mengurusnya.
pub(crate) async fn doc_forget(
    State(node): State<Node>,
    Json(req): Json<DocForgetReq>,
) -> impl IntoResponse {
    let topic = req.topic;
    if topic.is_empty() {
        return bad_request("topic kosong");
    }

    let path = doc_path(&node.docs_dir, &topic);
    // Pemeriksaan-lalu-hapus WAJIB berada DI DALAM kunci `docs`, satu blok dengan pemasangan
    // gerbang. Versi pertama menghitung `path.exists()` di luar kunci dan cuma menghapus kalau
    // hasilnya true — dan itu bisa dikalahkan balapan: untuk topic yang berkasnya belum ada
    // (mis. baru di-fold lewat PHP tanpa join), `merge_and_emit` bisa menang mengambil kunci,
    // menulis berkas BERISI riwayat penuh peer, lalu `forget` masuk dengan `ada_berkas=false`
    // dan tak pernah memanggil `remove_file`. Gerbangnya cuma di memori, jadi sesudah restart
    // percakapannya kembali utuh — tanpa satu pun galat.
    //
    // Urutan kunci `docs` → `forgotten` WAJIB sama dengan `merge_and_emit`. Dibalik, keduanya
    // saling menunggu dan jalur doc membeku total.
    let (ada_berkas, galat_hapus) = {
        let mut map = node.docs.lock().await;
        node.forgotten.lock().await.insert(topic.clone());
        map.remove(&topic);
        match std::fs::remove_file(&path) {
            Ok(()) => (true, None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, None),
            Err(e) => {
                warn!(topic = %topic, error = %e, "hapus berkas doc gagal");
                (true, Some(e.to_string()))
            }
        }
    };

    // Cabut langganan: buang sender DAN batalkan reader. Membuang salah satunya saja membuat
    // iroh-gossip tetap menganggap kita anggota swarm topic ini.
    //
    // Dilanjutkan APA PUN hasil penghapusan berkas. Versi pertama pulang `400` di sini kalau
    // `remove_file` gagal, dan itu meninggalkan keadaan paling buruk dari dua dunia: langganan
    // masih hidup dan berkasnya utuh, tapi topicnya tergerbang — jadi tiap snapshot yang masuk
    // ditolak dan percakapannya diam total, sampai restart menghapus gerbangnya dan riwayatnya
    // kembali. Kegagalannya dilaporkan di badan jawaban, bukan dengan berhenti separuh jalan.
    let tersubscribe = node.topics.lock().await.remove(&topic).is_some();
    if let Some((h, _)) = node.topic_readers.lock().await.remove(&topic) {
        h.abort();
    }
    node.topic_keys.lock().await.remove(&topic);
    node.topic_members.lock().await.remove(&topic);
    // Peer yang tercatat online di topic ini harus DIUMUMKAN turun, bukan cuma dibuang diam-diam
    // — `reader_cleanup` melakukan hal yang sama. Tanpa itu FE menyimpannya sebagai online
    // sampai reconnect berikutnya.
    let dijatuhkan = node.online_peers.lock().await.remove(&topic).unwrap_or_default();
    for peer in dijatuhkan {
        if !node.peer_online_elsewhere(&topic, &peer).await {
            emit(
                &node.events,
                json!({ "type": "presence", "topic": topic, "peer": peer, "online": false }),
            );
        }
    }

    emit(&node.events, json!({ "type": "doc_forgotten", "topic": topic }));
    Json(json!({
        "ok": galat_hapus.is_none(),
        "berkas_dihapus": ada_berkas && galat_hapus.is_none(),
        "langganan_dicabut": tersubscribe,
        "galat": galat_hapus
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocDeleteReq {
    topic: String,
    key: String,
}

pub(crate) async fn doc_delete(
    State(node): State<Node>,
    Json(req): Json<DocDeleteReq>,
) -> impl IntoResponse {
    match write_and_broadcast(&node, &req.topic, |store| store.delete(&req.key)).await {
        Ok(disiarkan) => {
            emit(&node.events, json!({ "type": "change", "topic": req.topic, "key": req.key, "value": null }));
            Json(json!({ "ok": true, "disiarkan": disiarkan })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

/// Terapkan mutasi lokal, simpan, lalu broadcast snapshot penuh (opaque) ke gossip.
/// @returns `true` kalau snapshotnya benar-benar menyeberang (broadcast gossip atau dorongan
/// terarah), `false` kalau ia cuma tersimpan lokal. Pemanggil MENERUSKAN angka itu ke jawaban
/// HTTP: tanpa ini, tulisan yang tersimpan tapi tak tersiar dilaporkan sukses polos, jadi DChat
/// menandai pesannya terkirim padahal peer belum melihatnya sama sekali.
async fn write_and_broadcast(
    node: &Node,
    topic: &str,
    mutate: impl FnOnce(&mut DocStore) -> Result<()>,
) -> Result<bool> {
    let snapshot = {
        let mut map = node.docs.lock().await;
        // Menulis ke sebuah topic juga pernyataan sengaja bahwa kita memakainya lagi. Jalur PHP
        // headless (`P2pService::docPut`) menulis TANPA join lebih dulu, jadi kalau gerbangnya
        // cuma dicabut di `join_doc`, pesan yang di-fold saat app tertutup akan menghidupkan
        // doc yang dilupakan sambil tetap menolak sinkronisasi dari peer.
        //
        // DI DALAM kunci `docs`, jadi ia dan `forget` saling meniadakan secara utuh: yang
        // mendapat kunci lebih dulu menang seluruhnya. Kalau tulis ini yang menang belakangan,
        // percakapannya memang lahir kembali — tapi berisi pesan baru itu saja, bukan riwayat
        // lama, dan itu perilaku yang sama dengan "dihapus lalu disapa lagi" yang sudah
        // terdokumentasi sebagai batas fitur ini.
        unforget_terkunci(node, &mut map, topic).await;
        let store = get_or_load(&mut map, &node.docs_dir, topic)?;
        // Mutasi yang gagal di tengah meninggalkan mutasi-mutasi SEBELUMNYA sudah diterapkan
        // di dokumen dalam memori: disk tak berubah dan tak ada broadcast, tapi
        // `GET /docs/entries` langsung menampilkannya, dan tulis BERIKUTNYA yang sukses akan
        // menyimpan + menyiarkan key-key hantu itu tanpa ada yang memintanya.
        //
        // Pembuangannya WAJIB di sini, selagi kunci masih dipegang. Membuangnya sesudah kunci
        // dilepas menyisakan jendela untuk tulis lain menyelinap, mendapat store cached yang
        // masih memuat hantunya, lalu MENYIMPAN dan MENYIARKANNYA — bentuk cacat yang sama
        // persis dengan memutuskan sesuatu dari pembacaan di luar kunci.
        if let Err(e) = mutate(store) {
            map.remove(topic);
            return Err(e);
        }
        // Satu serialisasi: byte yang sama dipakai untuk disk DAN kabel.
        let store = map.get_mut(topic).expect("baru dipakai di atas");
        store.save_returning_bytes()?
    };
    let sender = {
        let topics = node.topics.lock().await;
        match topics.get(topic) {
            Some((s, TopicMode::MergeDoc, _)) => Some(s.clone()),
            _ => None,
        }
    };
    // Snapshot yang melewati batas frame gossip TIDAK boleh disiarkan: `write_frame` menolaknya
    // dan error tulis itu membunuh koneksi ke tetangga untuk SEMUA topic, bukan cuma
    // menjatuhkan pesan ini. Perhatikan `sender.broadcast()` tetap membalas `Ok` dalam kasus
    // itu (ia cuma mengantre perintah), jadi cabang `Err` di bawah TAK PERNAH menangkapnya —
    // gagalnya senyap total sampai penjagaan ini ada.
    //
    // Gantinya: dorong lewat ALPN merge-sync ke tetangga yang sedang online. Itu dua arah,
    // jadi perubahan kita benar-benar terkirim — bukan sekadar "biarkan catch-up nanti",
    // karena di sisi penerima tak ada pemicu catch-up apa pun saat pengirim menulis.
    if snapshot.len() >= crate::fabric::GOSSIP_PAYLOAD_LIMIT {
        warn!(
            topic,
            size = snapshot.len(),
            limit = crate::fabric::GOSSIP_PAYLOAD_LIMIT,
            "snapshot doc melewati batas frame gossip — broadcast dilewati, colek + dorong lewat merge-sync"
        );
        // Colekan MERAMBAT (muat di frame, plumtree menyebarkannya ke seluruh swarm); dorongan
        // terarah hanya menjangkau ≤8 peer yang kita kenal. Keduanya dijalankan: colekan tak
        // sampai kalau kanal gossip topic ini sedang sepi, dorongan tak sampai ke anggota yang
        // tak kita kenal. Generasi = sidik jari snapshot, supaya salinan kembar colekan yang
        // datang lewat beberapa tetangga tak melahirkan tarikan berulang.
        let gen = to_hex(&Sha256::digest(&snapshot))[..16].to_string();
        crate::fabric::broadcast_sentinel(node, topic, TopicMode::MergeDoc, &gen).await;
        crate::fabric::resync_topic(
            node,
            topic,
            TopicMode::MergeDoc,
            crate::fabric::ResyncReason::Dorongan,
        )
        .await;
        Ok(true)
    } else if let Some(sender) = sender {
        if let Err(e) = sender.broadcast(Bytes::from(snapshot)).await {
            warn!(topic, error = %e, "broadcast doc snapshot gagal");
        }
        Ok(true)
    } else {
        // Tak ada langganan untuk topic ini → tulisannya tersimpan di disk dan TIDAK PERNAH
        // disiarkan. Tanpa cabang ini kejadiannya nol jejak: pesan
        // DChat, balasan proxy AI, dan pembaruan direktori sama-sama bisa mendarat di disk
        // lokal sambil dianggap terkirim, dan peer baru melihatnya kalau kelak ada catch-up
        // yang kebetulan menariknya.
        //
        // Dibiarkan `warn` alih-alih `Err` dengan sengaja: tulisannya BENAR-BENAR tersimpan,
        // jadi menggagalkan panggilannya akan berbohong ke arah sebaliknya. Yang dibutuhkan
        // cuma jejak — dan `resubscribe_missing_topics` (tick 5 menit) yang memulihkannya.
        warn!(
            topic,
            "tulis doc ke topic yang TIDAK tersubscribe — tersimpan lokal, tak disiarkan; menunggu resubscribe berkala untuk menyeberang"
        );
        Ok(false)
    }
}

#[derive(Deserialize)]
pub(crate) struct DocKeyReq {
    topic: String,
    #[serde(default)]
    peer: Option<String>,
    #[serde(default)]
    key_hex: Option<String>,
}

/// `POST /docs/key` — daftarkan kunci enkripsi topik doc (WS-E-P1). Dua bentuk:
/// - `{topic, peer}`    → 1:1: derive ECDH dari enc_pubkey peer (yang sudah terverifikasi
///   tanda tangan, lihat contacts.rs enc_pubkey_of) — deterministik, kedua sisi kunci sama.
/// - `{topic, key_hex}` → grup: kunci simetris acak dari pemanggil (didistribusi via mailbox).
pub(crate) async fn set_doc_key(
    State(node): State<Node>,
    Json(req): Json<DocKeyReq>,
) -> impl IntoResponse {
    if crate::util::parse_topic(&req.topic).is_none() {
        return bad_request("topic bukan 32-byte hex");
    }
    let key: [u8; 32] = if let Some(kh) = req.key_hex.filter(|s| !s.is_empty()) {
        match crate::util::decode_hex32(&kh) {
            Some(k) => k,
            None => return bad_request("key_hex bukan 32-byte hex"),
        }
    } else if let Some(peer) = req.peer.filter(|s| !s.is_empty()) {
        let peer_pub = node.contacts.lock().await.enc_pubkey_of(&peer);
        let Some(peer_pub) = peer_pub else {
            return bad_request("peer belum dikenal / enc_pubkey belum terverifikasi");
        };
        match derive_shared_key(&node.enc_secret, &peer_pub) {
            Some(k) => k,
            None => return bad_request("gagal derive shared key"),
        }
    } else {
        return bad_request("wajib salah satu: peer (1:1) atau key_hex (grup)");
    };
    node.remember_topic_key(&req.topic, key).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct DocEntriesQuery {
    topic: String,
}

/// `GET /docs` — enumerasi topic doc yang punya file `.automerge` DAN minimal 1 entri.
/// Kernel tetap buta domain: TIDAK mendekripsi value (tak butuh topic_key), cuma menghitung
/// jumlah key. Konsumen (penerima chat) memakainya untuk men-surface percakapan yang
/// pesannya di-fold saat app tertutup tapi topic-nya belum pernah di-join FE — mis. pesan
/// 1:1 pertama dari pengirim yang belum jadi kontak known. Mengembalikan `{topic, count}`.
pub(crate) async fn list_docs(State(node): State<Node>) -> impl IntoResponse {
    let mut rd = match tokio::fs::read_dir(&node.docs_dir).await {
        Ok(rd) => rd,
        Err(_) => return Json(json!({ "docs": [] })).into_response(),
    };
    let mut topics = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("automerge") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            topics.push(stem.to_string());
        }
    }
    let mut out = Vec::new();
    let mut map = node.docs.lock().await;
    for topic in topics {
        match get_or_load(&mut map, &node.docs_dir, &topic).map(|s| s.key_count()) {
            Ok(count) if count > 0 => {
                out.push(json!({ "topic": topic, "count": count }));
            }
            _ => continue,
        }
    }
    Json(json!({ "docs": out })).into_response()
}

pub(crate) async fn doc_list_entries(
    State(node): State<Node>,
    Query(q): Query<DocEntriesQuery>,
) -> impl IntoResponse {
    let topic_keys = node.keys_for_topic(&q.topic).await;
    let mut map = node.docs.lock().await;
    match get_or_load(&mut map, &node.docs_dir, &q.topic).and_then(|s| s.entries()) {
        Ok(entries) => {
            // Dekripsi value bertanda sebelum serve (WS-E-P1) — browser terima plaintext.
            let obj: serde_json::Map<String, serde_json::Value> = entries
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(dec_value(&topic_keys, &v))))
                .collect();
            Json(json!({ "entries": obj })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}
