//! Directory kontak — CRDT (di atas `DocStore`, key `contact:{id}:{field}`) disync ke
//! peer manapun via `CONTACT_SYNC_ALPN` (efek swarm). Menyimpan endpoint_id + nama +
//! enc_pubkey (X25519) tiap peer; `enc_pubkey` dipakai ECDH mailbox. Buta domain.

use std::path::Path;

use anyhow::{Context, Result};
use axum::{
    extract::{Path as AxPath, State},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::warn;

use crate::doc::DocStore;
use crate::state::Node;
use crate::util::{bad_request, emit, now_ms, verify_ed25519};

// /1 = protokol sync INCREMENTAL Automerge (digest-first delta, multi-ronde length-prefixed).
// /0 lama = full-snapshot dua arah — wire tak kompatibel, jadi versi dinaikkan supaya peer
// lama×baru tak saling korupsi (semua peer di-redeploy bareng).
pub(crate) const CONTACT_SYNC_ALPN: &[u8] = b"dlabsos/p2p/contact-sync/1";
const MAX_CONTACT_SNAPSHOT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Default)]
pub(crate) struct Contact {
    pub(crate) endpoint_id: String,
    pub(crate) nickname: Option<String>,
    pub(crate) enc_pubkey: Option<String>,
    /// Tanda tangan ed25519 si pemilik atas `enc_pubkey`-nya sendiri (hex). Mengikat
    /// enc_pubkey ke identitas endpoint_id supaya peer lain tak bisa memalsukan/menimpa
    /// kunci enkripsi lewat full-merge `ContactSyncProto` (anti-MITM mailbox).
    pub(crate) enc_pubkey_sig: Option<String>,
    pub(crate) updated_at: i64,
}

/// Directory kontak di atas `DocStore` flat-scalar (`contact:{id}:{field}` → string).
pub(crate) struct ContactStore {
    inner: DocStore,
    own: Option<OwnEntry>,
}

/// Entri diri yang dipegang di memori sejak boot, untuk dipasang lagi bila sync CRDT dari
/// peer menghapus atau menimpanya: kernel menolak event dari pengirim yang bukan kontak, dan
/// peer butuh `enc_pubkey` bertanda tangan untuk mailbox E2E, jadi entri diri tak boleh hilang.
struct OwnEntry {
    id: String,
    enc_pubkey: String,
    enc_pubkey_sig: String,
    nickname: Option<String>,
}

impl ContactStore {
    pub(crate) fn load_or_create(path: &Path) -> Result<Self> {
        let mut inner = DocStore::load_or_create(path)?;
        // Berkasnya memang ingin ada sejak boot. `DocStore::load_or_create` sengaja tak
        // menulis sendiri (lihat docblocknya), jadi di sini dipanggil terang-terangan.
        inner.save()?;
        Ok(Self { inner, own: None })
    }

    fn set(&mut self, id: &str, field: &str, value: &str, ts: i64) -> Result<()> {
        self.inner.put(&format!("contact:{id}:{field}"), value)?;
        self.inner
            .put(&format!("contact:{id}:updated_at"), &ts.to_string())?;
        Ok(())
    }

    /// Pastikan entri kontak ada (dipanggil pas nambah kontak) — nama sesungguhnya
    /// datang belakangan lewat `upsert_nickname` (broadcast si pemilik via sync).
    pub(crate) fn upsert(&mut self, id: &str, ts: i64) -> Result<()> {
        self.inner
            .put(&format!("contact:{id}:updated_at"), &ts.to_string())?;
        if self.is_own(id) {
            self.ensure_own()?;
        }
        Ok(())
    }

    pub(crate) fn upsert_nickname(&mut self, id: &str, name: &str, ts: i64) -> Result<()> {
        if let Some(own) = self.own.as_mut().filter(|o| o.id == id) {
            own.nickname = Some(name.to_string());
        }
        self.set(id, "nickname", name, ts)
    }

    /// Tulis enc_pubkey diri + tanda tangannya. `sig` = `identity.sign(pubkey_hex.bytes)`,
    /// dihitung caller (yang pegang secret_key ed25519). Keduanya menyebar via CRDT, tapi
    /// hanya pasangan yang sig-nya cocok endpoint_id yang dipercaya `enc_pubkey_of`.
    pub(crate) fn upsert_self_enc_pubkey(
        &mut self,
        id: &str,
        pubkey: &str,
        sig: &str,
        ts: i64,
    ) -> Result<()> {
        self.set(id, "enc_pubkey", pubkey, ts)?;
        self.set(id, "enc_pubkey_sig", sig, ts)?;
        self.own = Some(OwnEntry {
            id: id.to_string(),
            enc_pubkey: pubkey.to_string(),
            enc_pubkey_sig: sig.to_string(),
            nickname: self.nickname_of(id),
        });
        Ok(())
    }

    fn is_own(&self, id: &str) -> bool {
        self.own.as_ref().is_some_and(|o| o.id == id)
    }

    /// Pasang lagi entri diri: `enc_pubkey`/sig ditegakkan persis (deterministik untuk satu
    /// identitas), nickname dan `updated_at` hanya bila hilang, supaya dua daemon beridentitas
    /// sama dengan nickname berbeda tetap konvergen lewat LWW. `true` bila ada yang ditulis.
    pub(crate) fn ensure_own(&mut self) -> Result<bool> {
        let Some(own) = self.own.as_ref() else {
            return Ok(false);
        };
        let id = own.id.clone();
        let strict = [
            ("enc_pubkey", own.enc_pubkey.clone()),
            ("enc_pubkey_sig", own.enc_pubkey_sig.clone()),
        ];
        let nickname = own.nickname.clone();
        let mut wrote = false;
        for (field, value) in strict {
            let key = format!("contact:{id}:{field}");
            match self.inner.get(&key)? {
                Some(have) if have == value => continue,
                Some(_) => warn!(field, "entri kontak diri ditimpa peer dengan nilai lain; dipasang lagi"),
                None => {}
            }
            self.inner.put(&key, &value)?;
            wrote = true;
        }
        if let Some(name) = nickname {
            let key = format!("contact:{id}:nickname");
            if self.inner.get(&key)?.is_none_or(|n| n.is_empty()) {
                self.inner.put(&key, &name)?;
                wrote = true;
            }
        }
        let stamp = format!("contact:{id}:updated_at");
        if wrote || self.inner.get(&stamp)?.is_none() {
            self.inner.put(&stamp, &now_ms().to_string())?;
            wrote = true;
        }
        Ok(wrote)
    }

    pub(crate) fn remove(&mut self, id: &str) -> Result<()> {
        anyhow::ensure!(!self.is_own(id), "kontak diri tak bisa dihapus");
        for field in ["nickname", "enc_pubkey", "enc_pubkey_sig", "updated_at"] {
            let _ = self.inner.delete(&format!("contact:{id}:{field}"));
        }
        Ok(())
    }

    pub(crate) fn list(&mut self) -> Result<Vec<Contact>> {
        use std::collections::BTreeMap;
        let mut acc: BTreeMap<String, Contact> = BTreeMap::new();
        for (key, value) in self.inner.entries()? {
            let mut parts = key.splitn(3, ':');
            if parts.next() != Some("contact") {
                continue;
            }
            let Some(id) = parts.next() else { continue };
            let Some(field) = parts.next() else { continue };
            let c = acc.entry(id.to_string()).or_default();
            c.endpoint_id = id.to_string();
            match field {
                "nickname" => c.nickname = Some(value),
                "enc_pubkey" => c.enc_pubkey = Some(value),
                "enc_pubkey_sig" => c.enc_pubkey_sig = Some(value),
                "updated_at" => c.updated_at = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        Ok(acc.into_values().collect())
    }

    pub(crate) fn is_known(&mut self, id: &str) -> bool {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .any(|c| c.endpoint_id == id)
    }

    /// Nickname yang tersimpan untuk `id` (kosong → `None`). Dipakai baca nickname-diri
    /// yang dilahirkan daemon di `prepare_local` (presence heartbeat, snapshot SSE
    /// `identity`, `/identity`).
    pub(crate) fn nickname_of(&mut self, id: &str) -> Option<String> {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.endpoint_id == id)
            .and_then(|c| c.nickname)
            .filter(|s| !s.is_empty())
    }

    /// enc_pubkey peer, HANYA bila tanda tangan pemiliknya valid (mengikat kunci ke
    /// endpoint_id). Kunci tanpa sig / sig palsu → `None` (fail-closed): peer jahat tak
    /// bisa membajak jalur enkripsi mailbox dgn menimpa `enc_pubkey` lewat sync CRDT.
    pub(crate) fn enc_pubkey_of(&mut self, id: &str) -> Option<String> {
        let c = self
            .list()
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.endpoint_id == id)?;
        let pubkey = c.enc_pubkey.filter(|s| !s.is_empty())?;
        let sig = c.enc_pubkey_sig.filter(|s| !s.is_empty())?;
        verify_ed25519(id, &sig, pubkey.as_bytes()).then_some(pubkey)
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        self.inner.save()
    }

    /// Protokol sync incremental (digest-first) — teruskan ke DocStore. Lihat `doc.rs`.
    pub(crate) fn sync_generate(&mut self, st: &mut automerge::sync::State) -> Option<Vec<u8>> {
        self.inner.sync_generate(st)
    }

    pub(crate) fn sync_receive(
        &mut self,
        st: &mut automerge::sync::State,
        bytes: &[u8],
        reasserted: &mut bool,
    ) -> Result<bool> {
        let applied = self.inner.sync_receive(st, bytes)?;
        // Sekali per sesi sync: sisa perselisihan entri diri dibereskan tick maintenance, bukan ping-pong 64 ronde.
        if applied && !*reasserted && self.ensure_own()? {
            *reasserted = true;
        }
        Ok(applied)
    }
}

// --- HTTP -------------------------------------------------------------------

/// Konteks visibilitas kontak — dirakit sekali per request, dipakai `list_contacts` DAN
/// `search_contacts` supaya keduanya tak pernah berbeda pendapat: kalau vonis ghost dihitung
/// ulang secara terpisah di tiap handler, ghost yang sudah disembunyikan di daftar kontak bisa
/// tetap muncul lewat jalur pencarian direktori.
///
/// Tiap lock diambil → di-clone → DILEPAS. `liveness` adalah lock LEAF: pola ini yang
/// menegakkannya secara struktural, bukan sekadar janji di komentar.
struct Visibility {
    now: i64,
    policy: crate::liveness::LivenessPolicy,
    self_id: String,
    pinned: std::collections::HashSet<String>,
    online: std::collections::HashSet<String>,
    liveness: std::collections::BTreeMap<String, crate::liveness::LivenessEntry>,
}

impl Visibility {
    async fn build(node: &Node) -> Self {
        let pinned = node.pins.lock().await.list().into_iter().collect();
        let online = node.online_peer_ids().await.into_iter().collect();
        let liveness = node.liveness.lock().await.snapshot();
        Self {
            now: now_ms(),
            policy: node.liveness_policy,
            self_id: node.self_id.clone(),
            pinned,
            online,
            liveness,
        }
    }

    /// Ghost pruning READ-TIME (non-destruktif): sembunyikan kontak yang TERBUKTI MATI.
    /// Data TETAP di CRDT — tak dihapus → tak ada ping-pong anti-entropy/presence, dan satu
    /// bukti hidup dari sumber mana pun langsung memunculkannya kembali.
    ///
    /// Escape hatch (selalu tampil): diri sendiri, `trusted` (QR/mDNS), `pinned`
    /// (auto-connect/"tim saya" — kontak yang pernah diajak chat otomatis masuk sini), dan
    /// yang sedang online.
    ///
    /// Klausa `updated_at <= CONTACT_FRESH_MS` SENGAJA TIDAK dipakai di sini, dan JANGAN
    /// di-OR-kan dengan predikat lain: `updated_at` adalah waktu perubahan KONTEN
    /// (nickname/enc_pubkey), bukan last-seen, sehingga ghost dari sesi minggu ini selalu
    /// "segar" dan lolos. Menambahkannya sebagai OR = membuka lagi celah yang sama.
    /// `CONTACT_FRESH_MS` tetap dipakai `spawn_maintenance` untuk memilih target sync —
    /// peran yang memang sah.
    /// VONIS saja — sengaja tak melihat `hide_enabled`, supaya kill switch tak ikut
    /// memadamkan field diagnostik `stale` (kalau vonisnya ikut padam, `P2P_LIVENESS_HIDE=0`
    /// jadi buta: tak ada cara melihat SIAPA yang akan disembunyikan saat dinyalakan lagi).
    fn stale(&self, id: &str, trusted: bool) -> bool {
        if id == self.self_id || trusted || self.pinned.contains(id) || self.online.contains(id) {
            return false;
        }
        crate::liveness::is_stale(self.liveness.get(id), self.now, self.policy)
    }

    /// Vonis DITINDAK — ini yang memfilter. Kill switch bekerja di sini.
    fn hidden(&self, id: &str, trusted: bool) -> bool {
        self.policy.hide_enabled && self.stale(id, trusted)
    }

    fn entry(&self, id: &str) -> crate::liveness::LivenessEntry {
        self.liveness.get(id).copied().unwrap_or_default()
    }
}

#[derive(Deserialize)]
pub(crate) struct ListContactsQuery {
    /// `1` → jangan sembunyikan yang stale, cukup tandai `"stale": true`. Dipakai
    /// diagnosis/uji supaya "tersembunyi" bisa dibedakan dari "terhapus".
    #[serde(default)]
    include_stale: Option<String>,
}

fn wants_stale(v: &Option<String>) -> bool {
    matches!(v.as_deref(), Some("1") | Some("true") | Some("yes"))
}

pub(crate) async fn list_contacts(
    State(node): State<Node>,
    axum::extract::Query(params): axum::extract::Query<ListContactsQuery>,
) -> impl IntoResponse {
    let list = {
        let mut store = node.contacts.lock().await;
        match store.list() {
            Ok(list) => list,
            Err(e) => return bad_request(&e.to_string()),
        }
    };
    let vis = Visibility::build(&node).await;
    let include_stale = wants_stale(&params.include_stale);
    let trust = node.trust.lock().await;
    let local_names = node.local_names.lock().await;
    let out: Vec<_> = list
        .into_iter()
        .filter_map(|c| {
            let trusted = trust.is_trusted(&c.endpoint_id);
            let stale = vis.stale(&c.endpoint_id, trusted);
            if vis.hidden(&c.endpoint_id, trusted) && !include_stale {
                return None;
            }
            let lv = vis.entry(&c.endpoint_id);
            Some(json!({
                "endpoint_id": c.endpoint_id,
                "nickname": c.nickname,
                // Gabung dari store LOKAL (bukan CRDT) — persis pola `trusted` dari trust.rs.
                "local_name": local_names.get(&c.endpoint_id),
                "enc_pubkey": c.enc_pubkey,
                "trusted": trusted,
                "updated_at": c.updated_at,
                // Fakta TRANSPORT ("peer menjawab QUIC pada t"), bukan semantik domain — sah
                // diekspos kernel, dan inilah yang bikin ghost pruning bisa dibuktikan lewat
                // curl+jq alih-alih menatap UI.
                "last_ok": lv.last_ok_ms,
                "first_seen": lv.first_seen_ms,
                "fail_streak": lv.fail_streak,
                "stale": stale,
            }))
        })
        .collect();
    Json(json!({ "contacts": out })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct SearchContactsQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    include_stale: Option<String>,
}

const SEARCH_LIMIT_DEFAULT: usize = 20;
const SEARCH_LIMIT_MAX: usize = 100;

/// Cari di direktori kontak (bisa besar) — server-side supaya browser tak perlu
/// narik seluruh `ContactStore` tiap dialog "tambah kontak" dibuka.
pub(crate) async fn search_contacts(
    State(node): State<Node>,
    axum::extract::Query(params): axum::extract::Query<SearchContactsQuery>,
) -> impl IntoResponse {
    let q = params.q.trim().to_lowercase();
    let limit = params
        .limit
        .unwrap_or(SEARCH_LIMIT_DEFAULT)
        .clamp(1, SEARCH_LIMIT_MAX);
    let list = {
        let mut store = node.contacts.lock().await;
        match store.list() {
            Ok(list) => list,
            Err(e) => return bad_request(&e.to_string()),
        }
    };
    let vis = Visibility::build(&node).await;
    let include_stale = wants_stale(&params.include_stale);
    let trust = node.trust.lock().await;
    let local_names = node.local_names.lock().await;
    let out: Vec<_> = list
        .into_iter()
        .filter(|c| {
            q.is_empty()
                || c.nickname
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&q))
                || local_names
                    .get(&c.endpoint_id)
                    .is_some_and(|n| n.to_lowercase().contains(&q))
                || c.endpoint_id.to_lowercase().contains(&q)
        })
        // Predikat visibilitas yang SAMA dengan `list_contacts` — kalau jalur ini dilewatkan,
        // ghost tetap muncul di "Cari di direktori global" dan fix-nya setengah lagi.
        .filter_map(|c| {
            let trusted = trust.is_trusted(&c.endpoint_id);
            let stale = vis.stale(&c.endpoint_id, trusted);
            if vis.hidden(&c.endpoint_id, trusted) && !include_stale {
                return None;
            }
            Some(json!({
                "endpoint_id": c.endpoint_id,
                "nickname": c.nickname,
                "trusted": trusted,
                "stale": stale,
            }))
        })
        .take(limit)
        .collect();
    Json(json!({ "contacts": out })).into_response()
}

#[derive(Deserialize)]
pub(crate) struct UpsertContactReq {
    endpoint_id: String,
    #[serde(default)]
    trusted: bool,
    #[serde(default)]
    qr_nonce: Option<String>,
}

pub(crate) async fn upsert_contact(
    State(node): State<Node>,
    Json(req): Json<UpsertContactReq>,
) -> impl IntoResponse {
    if crate::util::decode_hex32(&req.endpoint_id).is_none() {
        return bad_request("endpoint_id bukan hex 32-byte valid");
    }
    if req.trusted {
        let via_mdns = node.lan_neighbors.lock().await.contains_key(&req.endpoint_id);
        let via_qr = match (&req.qr_nonce, req.endpoint_id.parse()) {
            (Some(nonce), Ok(peer)) => crate::trust::verify_qr_nonce(&node, peer, nonce).await,
            _ => false,
        };
        if !via_mdns && !via_qr {
            return bad_request("trusted cuma boleh dari mDNS-neighbor atau QR terverifikasi");
        }
    }
    let ts = now_ms();
    {
        let mut store = node.contacts.lock().await;
        if let Err(e) = store.upsert(&req.endpoint_id, ts).and_then(|_| store.save()) {
            return bad_request(&e.to_string());
        }
    }
    if req.trusted {
        if let Err(e) = node.trust.lock().await.set(&req.endpoint_id, true) {
            return bad_request(&e.to_string());
        }
    }
    // Kontak baru: picu contact-sync awal (best-effort) supaya enc_pubkey/nickname peer
    // langsung ke-fetch — tanpa ini kontak baru tak pernah di-sync sampai expired (30 hari)
    // atau di-pin (lihat spawn_maintenance). Peer offline saat add → gagal diam-diam, lalu
    // di-retry tick maintenance (yang kini juga menyertakan kontak ber-enc_pubkey null).
    if let Some(peer) = req
        .endpoint_id
        .parse::<iroh::EndpointId>()
        .ok()
        .filter(|_| req.endpoint_id != node.self_id)
    {
        let node = node.clone();
        tokio::spawn(async move {
            let _ = sync_contacts_with_peer(&node, peer).await;
        });
    }
    Json(json!({ "ok": true })).into_response()
}

pub(crate) async fn remove_contact(
    State(node): State<Node>,
    AxPath(endpoint_id): AxPath<String>,
) -> impl IntoResponse {
    // Guard `contacts` DILEPAS sebelum menyentuh store lokal lain. Bukan kosmetik: `liveness`
    // adalah lock leaf yang diambil tiap pesan gossip masuk & tiap accept ALPN, dan `flush()`
    // menulis disk secara blocking — memegangnya di bawah guard `contacts` berarti (a) satu
    // DELETE kontak membekukan jalur panas selama tulis disk, dan (b) sisi `contacts→liveness`
    // dari calon deadlock ABBA terpasang, siap menggantung siapa pun yang kelak menyentuh
    // `contacts` dari dalam guard `liveness`.
    let hasil = {
        let mut store = node.contacts.lock().await;
        store.remove(&endpoint_id).and_then(|_| store.save())
    };
    match hasil {
        Ok(()) => {
            let _ = node.trust.lock().await.set(&endpoint_id, false);
            let _ = node.local_names.lock().await.set(&endpoint_id, None);
            {
                let mut lv = node.liveness.lock().await;
                lv.forget(&endpoint_id);
                let _ = lv.flush();
            }
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct SetLocalNameReq {
    local_name: String,
}

/// Set/hapus override nama lokal. Sekarang menulis ke store LOKAL PRIVAT (local_names.rs),
/// BUKAN CRDT — tak lagi ter-broadcast ke swarm (fix privasi/spoof, WS-F). Path HTTP tetap
/// `/crdt/contacts/{id}/local-name` demi kompatibilitas FE (Laravel/client.js tak berubah),
/// tapi datanya sepihak: string kosong → hapus override.
pub(crate) async fn set_local_name(
    State(node): State<Node>,
    AxPath(endpoint_id): AxPath<String>,
    Json(req): Json<SetLocalNameReq>,
) -> impl IntoResponse {
    let mut store = node.local_names.lock().await;
    match store.set(&endpoint_id, Some(req.local_name.as_str())) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

// --- sync ALPN (protokol sync INCREMENTAL Automerge, digest-first, dua arah) --

/// Jaring anti-loop protokol sync — kalau peer/malformed tak pernah sinyal "done".
const SYNC_MAX_ROUNDS: usize = 64;

/// Timeout per-read sisi RESPONDER (initiator sudah dilindungi timeout caller di `sync_bounded`).
/// Tanpa ini, peer jahat yang jaga koneksi hidup tapi kirim byte lambat/berhenti tanpa `finish`
/// menggantung task handler tak-terbatas (slow-loris → resource exhaustion).
const SYNC_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// Tulis satu frame length-prefixed (u32 BE + bytes). `data` kosong (len=0) = sinyal
/// "tak ada lagi yang mau kukirim" (generate → None).
async fn write_sync_frame(send: &mut iroh::endpoint::SendStream, data: &[u8]) -> Result<()> {
    send.write_all(&(data.len() as u32).to_be_bytes()).await?;
    if !data.is_empty() {
        send.write_all(data).await?;
    }
    Ok(())
}

/// Baca satu frame length-prefixed. Kosong = peer "done". Frame > `max` ditolak (anti-abuse memori).
async fn read_sync_frame(recv: &mut iroh::endpoint::RecvStream, max: usize) -> Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf)
        .await
        .context("baca panjang frame sync")?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > max {
        anyhow::bail!("frame sync kelewat besar: {len}");
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf)
        .await
        .context("baca isi frame sync")?;
    Ok(buf)
}

/// Sync kontak dua arah dengan `peer` via protokol sync incremental Automerge (sisi initiator).
/// Kirim heads/bloom kecil dulu, lalu HANYA delta yang masing-masing kurang — kalau sudah sama,
/// cuma beberapa byte lalu selesai (dibanding full-snapshot naif ~14KB tiap kali). Return 1 kalau
/// ContactStore lokal berubah, 0 kalau tidak (dipakai caller sekadar sinyal). Error koneksi di
/// tengah = break, perubahan yang keburu ter-apply TETAP disimpan (best-effort).
pub(crate) async fn sync_contacts_with_peer(node: &Node, peer: iroh::EndpointId) -> Result<usize> {
    let conn = node
        .endpoint
        .connect(peer, CONTACT_SYNC_ALPN)
        .await
        .context("connect contact-sync")?;
    let (mut send, mut recv) = conn.open_bi().await.context("open_bi contact-sync")?;

    let mut st = automerge::sync::State::new();
    let mut changed = false;
    let mut peer_done = false;
    let mut reasserted = false;

    for _ in 0..SYNC_MAX_ROUNDS {
        // Lock singkat utk generate — TIDAK melintasi await jaringan.
        let msg = { node.contacts.lock().await.sync_generate(&mut st) };
        let local_done = msg.is_none();
        if write_sync_frame(&mut send, &msg.unwrap_or_default())
            .await
            .is_err()
        {
            break;
        }
        if local_done && peer_done {
            break;
        }
        let reply = match read_sync_frame(&mut recv, MAX_CONTACT_SNAPSHOT).await {
            Ok(r) => r,
            Err(_) => break,
        };
        peer_done = reply.is_empty();
        if !reply.is_empty() {
            match {
                let mut store = node.contacts.lock().await;
                store.sync_receive(&mut st, &reply, &mut reasserted)
            } {
                Ok(applied) => changed |= applied,
                Err(_) => break,
            }
        }
        if local_done && peer_done {
            break;
        }
    }
    let _ = send.finish();

    if changed {
        node.contacts.lock().await.save()?;
        // FE reaktif: directory berubah dari sisi kita (mis. nickname peer terbaru).
        emit(&node.events, json!({ "type": "contacts" }));
    }
    Ok(usize::from(changed))
}

#[derive(Clone)]
pub(crate) struct ContactSyncProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for ContactSyncProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContactSyncProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for ContactSyncProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        // Bukti hidup INBOUND: kanal QUIC iroh terautentikasi, jadi `remote_id()` = bukti
        // kriptografis "peer ini hidup dan baru saja bicara ke kita". Inilah yang menutup
        // kasus peer yang HIDUP tapi tak pernah bisa kita dial (NAT simetris/inbound-only) —
        // tanpa hook ini, dia akan terus menumpuk fail_streak lalu salah divonis ghost.
        crate::liveness::mark_alive(&self.node, &conn.remote_id().to_string()).await;
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            // Sisi responder: BACA dulu lalu balas (mirror initiator supaya tak deadlock —
            // initiator selalu kirim duluan). Protokol & framing sama.
            let mut st = automerge::sync::State::new();
            let mut changed = false;
            let mut reasserted = false;
            for _ in 0..SYNC_MAX_ROUNDS {
                // Timeout per-read (anti slow-loris) — beda dari initiator yang dilindungi caller.
                let incoming = match tokio::time::timeout(
                    SYNC_READ_TIMEOUT,
                    read_sync_frame(&mut recv, MAX_CONTACT_SNAPSHOT),
                )
                .await
                {
                    Ok(Ok(f)) => f,
                    _ => break, // timeout ATAU error baca
                };
                // peer_done per-iterasi (responder tak perlu carry lintas ronde: break dicek
                // di akhir iterasi yang sama dengan bacaannya).
                let peer_done = incoming.is_empty();
                if !incoming.is_empty() {
                    // Samakan dgn initiator: error apply = break (jangan telan & spin s/d 64
                    // ronde dgn `st` inkonsisten pada input korup).
                    match {
                        let mut store = self.node.contacts.lock().await;
                        store.sync_receive(&mut st, &incoming, &mut reasserted)
                    } {
                        Ok(applied) => changed |= applied,
                        Err(_) => break,
                    }
                }
                let msg = { self.node.contacts.lock().await.sync_generate(&mut st) };
                let local_done = msg.is_none();
                if write_sync_frame(&mut send, &msg.unwrap_or_default())
                    .await
                    .is_err()
                {
                    break;
                }
                if local_done && peer_done {
                    break;
                }
            }
            let _ = send.finish();
            if changed {
                let _ = self.node.contacts.lock().await.save();
                // FE reaktif: peer mengirim update directory (mis. nickname baru) & ter-merge.
                emit(&self.node.events, json!({ "type": "contacts" }));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "p2pd-contacts-{name}-{}.automerge",
            std::process::id()
        ))
    }

    #[test]
    fn enc_pubkey_of_requires_valid_owner_signature() {
        let path = tmp("encbind");
        let mut store = ContactStore::load_or_create(&path).unwrap();
        let id_key = iroh::SecretKey::generate();
        let id = id_key.public().to_string();
        let enc = "ab".repeat(32); // 64 hex = 32 byte X25519 pubkey (dummy)
        let sig = crate::util::to_hex(&id_key.sign(enc.as_bytes()).to_bytes());

        // Ditandatangani pemilik → diterima.
        store
            .upsert_self_enc_pubkey(&id, &enc, &sig, now_ms())
            .unwrap();
        assert_eq!(store.enc_pubkey_of(&id), Some(enc.clone()));

        // Poisoning: peer jahat menimpa enc_pubkey lewat merge, tanpa sig valid → ditolak.
        store.set(&id, "enc_pubkey", &"cd".repeat(32), now_ms()).unwrap();
        assert_eq!(
            store.enc_pubkey_of(&id),
            None,
            "enc_pubkey tanpa tanda tangan pemilik yang valid harus ditolak (anti-MITM)"
        );
        std::fs::remove_file(&path).ok();
    }

    /// Driver protokol sync in-memory (tanpa jaringan/framing): tukar pesan generate/receive
    /// dua arah sampai kedua sisi tak punya lagi yang dikirim (konvergen).
    fn drive_sync(a: &mut ContactStore, b: &mut ContactStore) {
        let mut sa = automerge::sync::State::new();
        let mut sb = automerge::sync::State::new();
        let (mut ra, mut rb) = (false, false);
        for _ in 0..SYNC_MAX_ROUNDS {
            let ma = a.sync_generate(&mut sa);
            let mb = b.sync_generate(&mut sb);
            if ma.is_none() && mb.is_none() {
                return;
            }
            if let Some(m) = ma {
                b.sync_receive(&mut sb, &m, &mut rb).unwrap();
            }
            if let Some(m) = mb {
                a.sync_receive(&mut sa, &m, &mut ra).unwrap();
            }
        }
        panic!("protokol sync tak konvergen dalam {SYNC_MAX_ROUNDS} ronde");
    }

    fn nick_map(store: &mut ContactStore) -> std::collections::HashMap<String, Option<String>> {
        store
            .list()
            .unwrap()
            .into_iter()
            .map(|c| (c.endpoint_id, c.nickname))
            .collect()
    }

    #[test]
    fn sync_protocol_converges_union_and_propagates_update() {
        let (pa, pb) = (tmp("sync-a"), tmp("sync-b"));
        let mut a = ContactStore::load_or_create(&pa).unwrap();
        let mut b = ContactStore::load_or_create(&pb).unwrap();

        // Disjoint: A kenal X, B kenal Y.
        a.upsert_nickname("x_endpoint", "nick-x", 1000).unwrap();
        b.upsert_nickname("y_endpoint", "nick-y", 1000).unwrap();

        drive_sync(&mut a, &mut b);

        // Konvergen: kedua store memuat union {X, Y} dengan nickname sama.
        for store in [&mut a, &mut b] {
            let m = nick_map(store);
            assert_eq!(m.get("x_endpoint"), Some(&Some("nick-x".to_string())));
            assert_eq!(m.get("y_endpoint"), Some(&Some("nick-y".to_string())));
        }

        // Sync ulang saat SUDAH identik → langsung konvergen (jalur "murah", tak panik).
        drive_sync(&mut a, &mut b);

        // Propagasi PERUBAHAN: pemilik X ubah nickname-nya (owner-only, tanpa konflik) → sync →
        // B melihat nilai baru. Inilah konvergensi perubahan yang jadi tujuan.
        a.upsert_nickname("x_endpoint", "nick-x-baru", 2000).unwrap();
        drive_sync(&mut a, &mut b);
        assert_eq!(
            nick_map(&mut b).get("x_endpoint"),
            Some(&Some("nick-x-baru".to_string())),
            "update owner harus merambat ke peer lewat protokol sync"
        );

        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    fn own_store(name: &str) -> (std::path::PathBuf, ContactStore, String, String) {
        let path = tmp(name);
        let mut store = ContactStore::load_or_create(&path).unwrap();
        let key = iroh::SecretKey::generate();
        let id = key.public().to_string();
        let enc = "ab".repeat(32);
        let sig = crate::util::to_hex(&key.sign(enc.as_bytes()).to_bytes());
        store.upsert_nickname(&id, "nick-diri", 1000).unwrap();
        store.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();
        (path, store, id, enc)
    }

    #[test]
    fn peer_removal_of_own_entry_is_reasserted_and_spreads_back() {
        let (pa, mut a, id, enc) = own_store("own-a");
        let pb = tmp("own-b");
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        drive_sync(&mut a, &mut b);
        assert_eq!(b.enc_pubkey_of(&id), Some(enc.clone()));

        b.remove(&id).unwrap();
        drive_sync(&mut a, &mut b);

        for store in [&mut a, &mut b] {
            assert!(store.is_known(&id), "entri diri harus kembali di kedua sisi");
            assert_eq!(store.enc_pubkey_of(&id), Some(enc.clone()));
            assert_eq!(store.nickname_of(&id), Some("nick-diri".to_string()));
        }
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn peer_overwrite_of_own_enc_pubkey_is_restored() {
        let (pa, mut a, id, enc) = own_store("own-ow-a");
        let pb = tmp("own-ow-b");
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        drive_sync(&mut a, &mut b);

        b.set(&id, "enc_pubkey", &"cd".repeat(32), now_ms()).unwrap();
        drive_sync(&mut a, &mut b);

        assert_eq!(a.enc_pubkey_of(&id), Some(enc.clone()));
        assert_eq!(b.enc_pubkey_of(&id), Some(enc));
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn own_entry_cannot_be_removed_locally_and_others_still_can() {
        let (pa, mut a, id, _) = own_store("own-rm");
        assert!(a.remove(&id).is_err());
        assert!(a.is_known(&id));

        a.upsert("y_endpoint", 1000).unwrap();
        a.remove("y_endpoint").unwrap();
        assert!(!a.is_known("y_endpoint"));
        assert!(!a.ensure_own().unwrap(), "entri diri utuh tak ditulis ulang");
        std::fs::remove_file(&pa).ok();
    }

    #[test]
    fn two_daemons_with_same_identity_and_different_nicknames_converge() {
        let key = iroh::SecretKey::generate();
        let id = key.public().to_string();
        let enc = "ab".repeat(32);
        let sig = crate::util::to_hex(&key.sign(enc.as_bytes()).to_bytes());
        let (pa, pb) = (tmp("same-id-a"), tmp("same-id-b"));
        let mut a = ContactStore::load_or_create(&pa).unwrap();
        let mut b = ContactStore::load_or_create(&pb).unwrap();
        a.upsert_nickname(&id, "nama-a", 1000).unwrap();
        a.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();
        b.upsert_nickname(&id, "nama-b", 1000).unwrap();
        b.upsert_self_enc_pubkey(&id, &enc, &sig, 1000).unwrap();

        drive_sync(&mut a, &mut b);
        assert!(!a.ensure_own().unwrap() && !b.ensure_own().unwrap());
        drive_sync(&mut a, &mut b);

        assert_eq!(a.nickname_of(&id), b.nickname_of(&id));
        assert_eq!(a.enc_pubkey_of(&id), Some(enc.clone()));
        assert_eq!(b.enc_pubkey_of(&id), Some(enc));
        std::fs::remove_file(&pa).ok();
        std::fs::remove_file(&pb).ok();
    }

    #[test]
    fn nickname_change_after_boot_is_the_one_reasserted() {
        let (pa, mut a, id, _) = own_store("own-nick");
        a.upsert_nickname(&id, "nama-baru", 2000).unwrap();
        a.inner.delete(&format!("contact:{id}:nickname")).unwrap();
        assert!(a.ensure_own().unwrap());
        assert_eq!(a.nickname_of(&id), Some("nama-baru".to_string()));
        std::fs::remove_file(&pa).ok();
    }
}
