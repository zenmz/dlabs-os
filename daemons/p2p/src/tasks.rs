//! Task background periodik: presence heartbeat (CF Worker), bootstrap direktori
//! sekali di awal + discovery direktori periodik (kandidat presence BARU), contact-sync
//! (cuma kontak expired) + mailbox retry/sweep + feed quarantine sweep. Semua best-effort,
//! buta domain.

use std::time::Duration;

use tracing::{info, warn};

use iroh::EndpointId;
use rand_core::{OsRng, RngCore};
use serde_json::json;

use crate::diagnostics::PING_ALPN;
use crate::mailbox::deliver_to_recipient;
use crate::settings::Settings;
use crate::state::{NeighborInfo, Node};
use crate::util::{emit, now_ms};

/// Kontak yang `updated_at`-nya masih dalam rentang ini dianggap fresh (baik lewat
/// sync langsung maupun kebawa gosip CRDT dari peer lain) — tick maintenance skip,
/// tak perlu connect ulang. Mencegah setiap peer connect ke semua kontak tiap tick
/// begitu direktori membesar (lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §2b).
pub(crate) const CONTACT_FRESH_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// Concurrency dial contact-sync per tick — sama persis BOOTSTRAP_CONCURRENCY,
/// sudah terbukti aman, tak perlu angka beda tanpa alasan.
const MAINTENANCE_CONCURRENCY: usize = 10;
/// Timeout per kandidat — sama BOOTSTRAP_CONNECT_TIMEOUT, biar peer lambat/mati
/// tak mengganjal slot selamanya (dicoba lagi tick berikutnya kalau masih expired).
const MAINTENANCE_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Batas JUMLAH kontak expired (non-pin) yang diproses per tick, TERLEPAS berapa
/// banyak yang sebenarnya expired — inilah yang menjamin satu tick 60s selalu
/// selesai dalam waktu terbatas walau direktori besar (100rb kontak): backlog
/// dikuras bertahap, paling basi (updated_at terlama) duluan, bukan sekali sikat
/// semua. Dgn concurrency 10 & timeout 15s, batch 50 ≈ 75s wall-clock terburuk
/// (5 gelombang × 15s) — dekat interval tick, cukup tanpa bikin tick menumpuk.
const MAINTENANCE_EXPIRED_BATCH: usize = 50;

/// EPIDEMIC ANTI-ENTROPY: berapa kontak known (acak, terlepas fresh/expired) yang di-sync
/// tiap tick maintenance — MELENGKAPI re-sync expired-only yang tak bikin perubahan konvergen.
/// Kecil (fan-out per node terbatas → anti-spam §2b terjaga), tapi karena sync kini
/// digest-first/MURAH (protokol incremental Automerge, `contacts.rs`), ronde 60s cukup untuk
/// merambatkan perubahan ke seluruh mesh dalam O(log N) ronde. Sampel ACAK = penyebaran epidemik.
const ANTIENTROPY_SAMPLE_SIZE: usize = 4;

/// Interval heartbeat ke presence CF KV. Workers KV free tier cuma 1000 write/hari —
/// tiap heartbeat = 2 put (endpoint_id + index handle), jadi interval 60s = ~2880
/// write/hari SATU daemon saja, sudah lewat kuota sendirian. 1 jam = 48 write/hari/
/// daemon, jauh lebih aman. TTL KV Worker (`presence-worker/src/index.js`) HARUS
/// ikut lebih longgar dari interval ini (buffer jitter/delay), jangan diubah sendiri
/// tanpa update yang satu lagi.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Interval retry/poll PENDEK saat precondition presence (`presence_url`(+`presence_name`))
/// belum lengkap — dipakai `spawn_presence_heartbeat` (loop) & `spawn_directory_bootstrap`
/// (poll fallback saat menunggu event `config_ready`). Kenapa 5 detik & kenapa AMAN dari spam
/// ke presence server: short-retry ini HANYA kejadian saat config.json belum siap (fresh
/// container: Laravel `writeDaemonConfig()` nulis config belasan s/d ratusan detik SETELAH
/// p2pd mulai baca Settings — race boot order non-deterministik), yaitu SEBELUM satu attempt
/// POST pun terjadi. Di heartbeat: begitu precondition lengkap, balik tidur penuh
/// `HEARTBEAT_INTERVAL`; POST yang GAGAL (server down) TIDAK memicu short-retry — tetap tidur
/// penuh — jadi node yang down-nya presence server tak pernah jadi vektor hammer. Di bootstrap:
/// cuma jaring lost-wakeup untuk event `config_ready` (lihat `spawn_directory_bootstrap`).
const PRESENCE_RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// Broadcast handle diri ke presence cache tiap `HEARTBEAT_INTERVAL` (kalau presence_url diisi).
/// Sekalian nulis ulang `nickname` sendiri ke `ContactStore` tiap tick — biar ganti nickname
/// lewat Settings ikut nyebar ke peer yang sudah sync TANPA perlu restart daemon (menulis
/// nickname cuma sekali di `prepare_local()` saat boot tak cukup untuk itu).
///
/// Adaptive sleep (opsi c): kalau precondition presence belum lengkap di suatu iterasi (fresh
/// container, config.json belum ditulis Laravel), tidur PENDEK (`PRESENCE_RETRY_INTERVAL`) lalu
/// baca ulang Settings — jangan langsung tidur 1 jam & bikin heartbeat molor sejam pertama.
/// Baru setelah satu attempt terjadi (precondition lengkap, POST sukses ATAU gagal) tidur penuh.
pub(crate) fn spawn_presence_heartbeat(node: Node) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            let cfg = Settings::load(&node.config_path);
            // Nama efektif = override `config.presence_name` (kalau ada) ATAU nickname-diri
            // yang sudah disemai daemon di ContactStore (`prepare_local`). Presence tak lagi
            // nunggu Laravel menulis `presence_name` → first-tick-race mati: node fresh
            // langsung terdaftar pakai nickname yang ia sudah punya sejak boot.
            let name = {
                let mut store = node.contacts.lock().await;
                let cfg_name = cfg.presence_name.clone().filter(|s| !s.is_empty());
                if let Some(ref n) = cfg_name {
                    if store
                        .upsert_nickname(&node.self_id, n, now_ms())
                        .and_then(|_| store.save())
                        .is_err()
                    {
                        warn!("gagal update nickname sendiri ke ContactStore");
                    }
                }
                cfg_name.or_else(|| store.nickname_of(&node.self_id))
            };
            match (cfg.presence_url.filter(|s| !s.is_empty()), name) {
                (Some(url), Some(handle)) => {
                    // Precondition lengkap → attempt POST (best-effort, silent-fail),
                    // lalu tidur penuh. POST gagal TIDAK memicu short-retry.
                    let _ = client
                        .post(format!("{url}/heartbeat"))
                        .json(&serde_json::json!({ "endpoint_id": node.self_id, "handle": handle }))
                        .send()
                        .await;
                    tokio::time::sleep(HEARTBEAT_INTERVAL).await;
                }
                _ => {
                    // Precondition belum lengkap (config.json belum siap) → retry pendek,
                    // bukan tidur 1 jam. Belum ada attempt POST → bukan vektor spam.
                    tokio::time::sleep(PRESENCE_RETRY_INTERVAL).await;
                }
            }
        }
    });
}

/// Tiap 60s: sync directory ke kontak "auto-connect" (pin, selalu penuh, lihat
/// pins.rs) + kontak yang datanya sudah expired (dibatasi `MAINTENANCE_EXPIRED_BATCH`
/// per tick, paling basi duluan — lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md
/// §2b kenapa harus dibatasi), coba teruskan titipan mailbox ke recipient yang
/// terjangkau, sapu titipan & quarantine feed yang kedaluwarsa.
pub(crate) fn spawn_maintenance(node: Node) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;

            {
                let mut store = node.contacts.lock().await;
                if store.ensure_own().unwrap_or(false) {
                    let _ = store.save();
                    emit(&node.events, json!({ "type": "contacts" }));
                }
            }

            let (contacts, mut expired, pinned, unresolved): (
                Vec<String>,
                Vec<(i64, String)>,
                Vec<String>,
                Vec<String>,
            ) = {
                let mut store = node.contacts.lock().await;
                let now = now_ms();
                let all: Vec<_> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.endpoint_id != node.self_id)
                    .collect();
                let contacts = all.iter().map(|c| c.endpoint_id.clone()).collect();
                // Kontak yang identitasnya belum resolve (enc_pubkey null) — mis. baru ditambah
                // & sync awal-nya (upsert_contact) gagal karena peer offline saat itu. Retry
                // tiap tick sampai terisi, jangan tunggu expired (30 hari).
                let unresolved = all
                    .iter()
                    .filter(|c| c.enc_pubkey.is_none())
                    .map(|c| c.endpoint_id.clone())
                    .collect();
                let expired = all
                    .into_iter()
                    .filter(|c| now.saturating_sub(c.updated_at) > CONTACT_FRESH_MS)
                    .map(|c| (c.updated_at, c.endpoint_id))
                    .collect();
                let pinned = node.pins.lock().await.list();
                (contacts, expired, pinned, unresolved)
            };
            expired.sort_by_key(|(ts, _)| *ts); // paling basi duluan → backlog tuntas merata lintas tick

            let pinned_set: std::collections::BTreeSet<String> = pinned.into_iter().collect();
            let mut targets: std::collections::BTreeSet<String> = pinned_set.clone();
            // Pin SELALU penuh tiap tick (kecil, "tim saya") — expired (non-pin, exclude
            // dobel) dibatasi MAINTENANCE_EXPIRED_BATCH, oldest-first.
            for (_, id) in expired
                .into_iter()
                .filter(|(_, id)| !pinned_set.contains(id))
                .take(MAINTENANCE_EXPIRED_BATCH)
            {
                targets.insert(id);
            }
            // Kontak belum-resolve (enc_pubkey null) — jaring pengaman kalau sync awal saat
            // add gagal (peer offline). Dibatasi batch yang sama, dedup lewat BTreeSet.
            for id in unresolved
                .into_iter()
                .filter(|id| !pinned_set.contains(id))
                .take(MAINTENANCE_EXPIRED_BATCH)
            {
                targets.insert(id);
            }
            // EPIDEMIC ANTI-ENTROPY: sampel ACAK kecil dari SEMUA kontak known (bukan cuma
            // expired) supaya PERUBAHAN (mis. nickname override) merambat konvergen lintas mesh,
            // tak nyangkut 30 hari. Dedup lewat BTreeSet; repeat acak = sampel < K, tak apa.
            // Murah karena sync kini digest-first.
            if !contacts.is_empty() {
                for _ in 0..ANTIENTROPY_SAMPLE_SIZE {
                    let idx = (OsRng.next_u32() as usize) % contacts.len();
                    targets.insert(contacts[idx].clone());
                }
            }
            info!(
                pinned = pinned_set.len(),
                targets = targets.len(),
                "tick maintenance: mulai contact-sync"
            );
            sync_bounded(&node, targets.into_iter().collect()).await;

            // Liveness: semai kontak baru, pangkas entri kontak yang sudah dihapus, lalu
            // buktikan sebagian kontak yang TIDAK tersentuh jalur lain.
            probe_liveness(&node, &contacts, &pinned_set).await;

            // Mailbox: teruskan titipan tersimpan ke recipient (kontak) yang terjangkau.
            for id in &contacts {
                for wire in node.mailbox_outbox.list_pending_for_recipient(id) {
                    let _ = deliver_to_recipient(&node, id, &wire).await;
                }
            }

            let now = now_ms();
            let m = node.mailbox_outbox.sweep_expired(now);
            let i = node.mailbox_inbox.sweep_expired(now);
            let q = node.feed_store.sweep_quarantine_expired(now);
            if m > 0 || i > 0 || q > 0 {
                tracing::info!(
                    mailbox_expired = m,
                    mailbox_inbox_expired = i,
                    feed_quarantine_expired = q,
                    "sweep periodik"
                );
            }
        }
    });
}

/// Berapa kontak yang dibuktikan hidup/mati per tick lewat probe khusus. Kecil: satu probe
/// = dial PING_ALPN + 8 byte, tapi ia menambah dial di atas `sync_bounded` yang sudah jalan.
const LIVENESS_PROBE_BATCH: usize = 8;
/// Probe serentak maksimum — setengah `GHOST_PROBE_CONCURRENCY`, karena ini jalan di tick
/// yang sama dengan contact-sync (yang sudah memakai `MAINTENANCE_CONCURRENCY` slot dial).
const LIVENESS_PROBE_CONCURRENCY: usize = 4;
/// Satu budget menyelubungi connect+ping — pola sama `GHOST_PROBE_TIMEOUT`.
const LIVENESS_PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// Sapuan bukti-hidup: semai `first_seen` kontak baru, pangkas entri kontak yang sudah
/// dihapus, lalu probe `LIVENESS_PROBE_BATCH` kontak yang PALING LAMA tak disentuh.
///
/// Kandidat sengaja mengecualikan pinned & online: pin sudah dibuktikan `spawn_pin_keepalive`
/// tiap 20 detik, dan yang online sudah dibuktikan lalu-lintas gossip — memprobe-nya lagi cuma
/// membakar dial. Yang tersisa persis populasi yang jadi sumber ghost: entri direktori yang
/// ditemukan lewat sync/presence tapi tak pernah diinteraksi siapa pun.
///
/// SAPUAN URUT, BUKAN ACAK. Sampel acak `ANTIENTROPY_SAMPLE_SIZE`(=4)/tick memberi tiap
/// kontak ~5760/N kesempatan per hari; pada N=5000 itu ~1,15×/hari dan cakupan penuhnya
/// ≈ `N·ln N / 4` tick ≈ 7,4 hari — jauh melewati TTL 24 jam, sehingga kontak HIDUP bisa
/// kehabisan TTL semata-mata karena tak pernah kebagian giliran. Round-robin `last_probe_ms`
/// menurunkan cakupan penuh jadi `N/8` tick (N=5000 ≈ 10,4 jam).
///
/// `seed_known`/`flush` HANYA di sini — sengaja tidak di handler GET (lihat liveness.rs).
async fn probe_liveness(
    node: &Node,
    contacts: &[String],
    pinned: &std::collections::BTreeSet<String>,
) {
    // `contacts` di tick ini berasal dari `store.list().unwrap_or_default()` — satu error
    // transien bikin ia KOSONG, dan `retain_known(∅)` akan membuang seluruh peta lalu
    // mempersistkannya (semua first_seen ter-reset, semua fail_streak hilang). Arahnya
    // fail-open, tapi tetap kehilangan state senyap. Direktori yang benar-benar kosong juga
    // tak punya apa pun untuk diprobe, jadi keluar lebih awal aman di kedua tafsir.
    if contacts.is_empty() {
        return;
    }
    let now = now_ms();
    let online: std::collections::HashSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    let sasaran = {
        let mut lv = node.liveness.lock().await;
        lv.seed_known(contacts, now);
        lv.retain_known(&contacts.iter().cloned().collect());
        let kandidat: Vec<String> = contacts
            .iter()
            .filter(|id| !pinned.contains(*id) && !online.contains(*id))
            .cloned()
            .collect();
        lv.probe_targets(&kandidat, LIVENESS_PROBE_BATCH)
    }; // lock dilepas SEBELUM dial — probe bisa makan 8 detik per peer.

    // Hasil dikumpulkan DULU, baru dicatat — lihat guard "jaringan kita sendiri" di bawah.
    let mut hasil: Vec<(String, bool)> = Vec::with_capacity(sasaran.len());
    for chunk in sasaran.chunks(LIVENESS_PROBE_CONCURRENCY) {
        let mut tugas = Vec::with_capacity(chunk.len());
        for raw in chunk {
            let Ok(id) = raw.parse::<EndpointId>() else {
                // endpoint_id sampah di direktori — tak akan pernah bisa dijangkau siapa pun.
                // Vonisnya tak bergantung jaringan, jadi dicatat langsung.
                crate::liveness::mark_fail(node, raw).await;
                continue;
            };
            let n = node.clone();
            let kunci = raw.clone();
            tugas.push(tokio::spawn(async move {
                let probe = async {
                    match n.endpoint.connect(id, PING_ALPN).await {
                        Ok(conn) => ping_conn(&conn).await,
                        Err(_) => false,
                    }
                };
                let hidup = matches!(
                    tokio::time::timeout(LIVENESS_PROBE_TIMEOUT, probe).await,
                    Ok(true)
                );
                (kunci, hidup)
            }));
        }
        for t in tugas {
            if let Ok(r) = t.await {
                hasil.push(r);
            }
        }
    }

    // GUARD "jaringan KITA yang mati, bukan mereka". `fail_streak` sesungguhnya mencatat
    // kegagalan dial KITA, bukan kematian MEREKA. Kalau uplink/relay kita putus berjam-jam
    // sementara daemon tetap hidup, tiap tick akan menggagalkan seluruh batch dan — sesudah
    // ambang terlampaui — SELURUH direktori lenyap sekaligus: persis mode gagal yang doktrin
    // liveness.rs bersumpah dihindari. Jadi kalau satu tick tak menghasilkan SATU pun bukti
    // hidup DAN tak ada peer online sama sekali, hasil tick itu dibuang, bukan dijadikan vonis.
    let ada_sukses = hasil.iter().any(|(_, hidup)| *hidup);
    if !hasil.is_empty() && !ada_sukses && online.is_empty() {
        warn!(
            diprobe = hasil.len(),
            "probe liveness: nol bukti hidup & nol peer online — dianggap jaringan kita yang \
             bermasalah, vonis tick ini dibuang"
        );
        return;
    }
    for (kunci, hidup) in hasil {
        if hidup {
            crate::liveness::mark_alive(node, &kunci).await;
        } else {
            crate::liveness::mark_fail(node, &kunci).await;
        }
    }

    let mut lv = node.liveness.lock().await;
    if let Err(e) = lv.flush() {
        warn!(error = %e, "gagal persist liveness.json");
    }
}

/// Dial+sync contact-sync ke `ids` dgn concurrency dibatasi `MAINTENANCE_CONCURRENCY`
/// & timeout per kandidat `MAINTENANCE_CONNECT_TIMEOUT` — pola JoinSet sama
/// `spawn_directory_bootstrap`, TANPA straggler-swap (itu spesifik bootstrap one-shot
/// time-boxed; di sini cukup timeout & coba lagi tick berikutnya kalau masih target).
async fn sync_bounded(node: &Node, ids: Vec<String>) {
    let mut pool: std::collections::VecDeque<String> = ids.into_iter().collect();
    let mut set: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();

    fn spawn_one(set: &mut tokio::task::JoinSet<()>, node: Node, id: String) {
        set.spawn(async move {
            let Ok(peer) = id.parse() else {
                warn!(peer = %id, "contact-sync tick: endpoint_id tak valid, skip");
                return;
            };
            match tokio::time::timeout(
                MAINTENANCE_CONNECT_TIMEOUT,
                crate::contacts::sync_contacts_with_peer(&node, peer),
            )
            .await
            {
                // Bukti hidup dicatat DI SINI, di luar guard `contacts` yang dipegang
                // `sync_contacts_with_peer` — `liveness` lock leaf, jangan bersarang.
                Ok(Ok(changed)) => {
                    info!(peer = %id, changed, "contact-sync tick sukses");
                    crate::liveness::mark_alive(&node, &id).await;
                }
                Ok(Err(e)) => {
                    warn!(peer = %id, error = %e, "contact-sync tick gagal");
                    crate::liveness::mark_fail(&node, &id).await;
                }
                Err(_) => {
                    warn!(peer = %id, "contact-sync tick timeout");
                    crate::liveness::mark_fail(&node, &id).await;
                }
            }
        });
    }

    for _ in 0..MAINTENANCE_CONCURRENCY {
        let Some(id) = pool.pop_front() else { break };
        spawn_one(&mut set, node.clone(), id);
    }
    while set.join_next().await.is_some() {
        if let Some(id) = pool.pop_front() {
            spawn_one(&mut set, node.clone(), id);
        }
    }
}

/// Sebarkan nickname diri SEGERA ke peer relevan — dipakai saat user ganti / pertama generate
/// nickname supaya nyampai dalam hitungan detik, bukan nunggu tick heartbeat 1 jam + maintenance
/// sync bounded (WS-D). Nickname-nya sendiri sudah ditulis ke ContactStore oleh pemanggil; ini
/// murni push via contact-sync yang sudah ada (reuse `sync_bounded`). Target = **online ∪ pinned
/// ∪ mDNS lan_neighbors** — bukan seluruh direktori (jaga prinsip §2b). lan_neighbors DITAMBAHKAN
/// karena celah nyata: dua peer se-LAN yang saling kenal lewat jembatan mDNS BELUM tentu
/// gossip-connected (contact-sync itu dial sekali, bukan langganan topic) → tanpa ini, nickname
/// yang digenerate SETELAH sync awal tak pernah nyampai ke neighbor (push miss → maintenance skip
/// kontak fresh → nyangkut null s/d expired 30 hari). Peer LAN murah dijangkau, push event-driven
/// (fire saat nickname berubah), jadi aman.
pub(crate) async fn push_self_nickname(node: &Node) {
    let mut targets: std::collections::BTreeSet<String> =
        node.online_peer_ids().await.into_iter().collect();
    for id in node.pins.lock().await.list() {
        targets.insert(id);
    }
    for id in node.lan_neighbors.lock().await.keys() {
        targets.insert(id.clone());
    }
    targets.remove(&node.self_id);
    if targets.is_empty() {
        return;
    }
    info!(targets = targets.len(), "push nickname segera ke peer terhubung (online ∪ pinned ∪ LAN)");
    sync_bounded(node, targets.into_iter().collect()).await;
}

// --- auto-connect keep-alive (pin) ------------------------------------------

const PIN_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const PIN_DIAL_TIMEOUT: Duration = Duration::from_secs(15);

/// Ping ringan pada koneksi yang sudah ada (PING_ALPN) — `true` kalau balas "pong".
/// Sekaligus keep-alive NAT/relay (aktivitas periodik cegah idle-timeout).
async fn ping_conn(conn: &iroh::endpoint::Connection) -> bool {
    let Ok((mut send, mut recv)) = conn.open_bi().await else {
        return false;
    };
    if send.write_all(b"ping").await.is_err() || send.finish().is_err() {
        return false;
    }
    matches!(recv.read_to_end(64).await, Ok(buf) if buf == b"pong")
}

/// Jalur transport aktif ke peer (direct/relay/mixed/unknown) — sekali baca remote_info.
async fn pin_path(node: &Node, peer: EndpointId) -> String {
    let Some(info) = node.endpoint.remote_info(peer).await else {
        return "unknown".to_string();
    };
    let (mut d, mut r) = (false, false);
    for a in info.addrs() {
        if !matches!(a.usage(), iroh::endpoint::TransportAddrUsage::Active) {
            continue;
        }
        match a.addr() {
            iroh::TransportAddr::Ip(_) => d = true,
            iroh::TransportAddr::Relay(_) => r = true,
            _ => {}
        }
    }
    match (d, r) {
        (true, true) => "mixed",
        (true, false) => "direct",
        (false, true) => "relay",
        _ => "unknown",
    }
    .to_string()
}

/// Catat status link pin → `true` kalau `connected` BERUBAH dari sebelumnya (utk memicu emit).
async fn record_pin_link(node: &Node, id: &str, connected: bool, path: String) -> bool {
    let berubah = {
        let mut links = node.pinned_links.lock().await;
        let prev = links.get(id).map(|l| l.connected).unwrap_or(false);
        let entry = links.entry(id.to_string()).or_default();
        entry.connected = connected;
        entry.path = path;
        if connected {
            entry.last_ok = now_ms();
        }
        prev != connected
    }; // guard `pinned_links` DILEPAS sebelum menyentuh `liveness` (lock leaf).
    if connected {
        crate::liveness::mark_alive(node, id).await;
    }
    berubah
}

/// Jaga koneksi HIDUP ke tiap kontak auto-connect (pin) — beda dari contact-sync yang cuma
/// dial sesaat lalu putus (`sync_bounded`). Tahan `Connection` iroh + ping ringan tiap
/// `PIN_KEEPALIVE_INTERVAL` (keep-alive NAT/relay) supaya pin BENAR-BENAR tersambung, dan
/// pancarkan transisi via event `pin_status` (dikonsumsi FE utk status auto-connect
/// live). Ini yang bikin auto-connect NYATA (keluhan #1) + memberi status (#2). Pin = "tim
/// saya" (kecil, bounded — §2b), jadi koneksi persisten wajar; TIDAK ke seluruh direktori.
pub(crate) fn spawn_pin_keepalive(node: Node) {
    tokio::spawn(async move {
        let mut conns: std::collections::HashMap<String, iroh::endpoint::Connection> =
            std::collections::HashMap::new();
        loop {
            tokio::time::sleep(PIN_KEEPALIVE_INTERVAL).await;
            let pinned: std::collections::BTreeSet<String> = node
                .pins
                .lock()
                .await
                .list()
                .into_iter()
                .filter(|id| id != &node.self_id)
                .collect();

            // Lepas koneksi + status utk pin yang sudah dicabut.
            let stale: Vec<String> = conns
                .keys()
                .filter(|id| !pinned.contains(*id))
                .cloned()
                .collect();
            for id in stale {
                conns.remove(&id);
                node.pinned_links.lock().await.remove(&id);
                emit(&node.events, json!({ "type": "pin_status", "peer": id, "connected": false }));
            }

            for id in &pinned {
                let Ok(peer) = id.parse::<EndpointId>() else {
                    continue;
                };
                // Reuse koneksi hidup kalau ping masih lolos; else dial ulang & tahan.
                let mut connected = false;
                if let Some(conn) = conns.get(id) {
                    if ping_conn(conn).await {
                        connected = true;
                    } else {
                        conns.remove(id);
                    }
                }
                if !connected {
                    if let Ok(Ok(conn)) = tokio::time::timeout(
                        PIN_DIAL_TIMEOUT,
                        node.endpoint.connect(peer, PING_ALPN),
                    )
                    .await
                    {
                        if ping_conn(&conn).await {
                            conns.insert(id.clone(), conn);
                            connected = true;
                        }
                    }
                }
                let path = if connected {
                    pin_path(&node, peer).await
                } else {
                    "unknown".to_string()
                };
                if record_pin_link(&node, id, connected, path).await {
                    emit(
                        &node.events,
                        json!({ "type": "pin_status", "peer": id, "connected": connected }),
                    );
                }
            }
        }
    });
}

/// Sekali di boot: baca semua doc yang PERNAH di-join (file `{topic}.automerge` yang
/// sudah tersimpan di `docs_dir` dari sesi sebelumnya) dan subscribe ulang gossip-nya —
/// supaya conversation yang sudah pernah dibuka TETAP nerima pesan & tersinkron walau
/// yang tadinya men-trigger join (browser/plugin) sekarang tak lagi jalan. Tanpa ini,
/// subscription gossip cuma state in-memory (`node.topics`, lihat fabric.rs) — daemon
/// restart atau browser ditutup = topic "lupa", pesan baru nyangkut sampai ada yang
/// join manual lagi. Kernel tetap buta domain: topic cuma nama file di disk, tak tahu
/// itu conversation 1:1/grup/apa — bootstrap dial pakai seluruh kontak yang sudah
/// dikenal (cukup buat gossip nemu jalan masuk swarm topic itu lagi).
pub(crate) fn spawn_resubscribe_known_topics(node: Node) {
    tokio::spawn(async move {
        let (docs, feeds) = resubscribe_missing_topics(&node).await;
        info!(docs, feeds, "resubscribe topic dari disk selesai");
    });
}

/// Pasang langganan untuk topic yang punya jejak di disk tapi TIDAK ada di `node.topics`.
/// Kembalikan (jumlah doc, jumlah feed) yang baru dipasang.
///
/// Dipanggil dua kali: sekali saat boot (registry in-memory, jadi restart = semua langganan
/// lupa) DAN tiap tick `spawn_gossip_health`. Tick itu penting: `reader_cleanup` mencabut
/// entri saat readernya mati, dan tanpa penyembuh berkala satu error transien dari stream
/// gossip akan mencabut langganan itu untuk SISA UMUR PROSES — `feed_append` lalu menyimpan
/// lokal tanpa broadcast, yaitu menukar gagal-zombie dgn gagal-hilang. Sama-sama senyap.
///
/// Kernel tetap buta domain: topic cuma nama file/direktori di disk, bootstrap = seluruh
/// kontak yang dikenal (cukup untuk menemukan jalan masuk ke swarm topic itu lagi).
async fn resubscribe_missing_topics(node: &Node) -> (usize, usize) {
    let mut doc_topics = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&node.docs_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("automerge") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                doc_topics.push(stem.to_string());
            }
        }
    }
    let feed_topics = node.feed_store.list_feeds();
    if doc_topics.is_empty() && feed_topics.is_empty() {
        return (0, 0);
    }

    let known: std::collections::HashSet<String> =
        node.topics.lock().await.keys().cloned().collect();
    let wanted: Vec<(String, crate::state::TopicMode)> = doc_topics
        .into_iter()
        .map(|t| (t, crate::state::TopicMode::MergeDoc))
        .chain(
            feed_topics
                .into_iter()
                .map(|t| (t, crate::state::TopicMode::AppendFeed)),
        )
        .filter(|(t, _)| !known.contains(t))
        .collect();
    if wanted.is_empty() {
        return (0, 0);
    }

    let bootstrap = known_contact_ids(node).await;
    let (mut docs, mut feeds) = (0, 0);
    for (topic, mode) in &wanted {
        match crate::fabric::ensure_subscribed(node, topic, *mode, bootstrap.clone()).await {
            Ok(_) => match mode {
                crate::state::TopicMode::MergeDoc => docs += 1,
                _ => feeds += 1,
            },
            Err(e) => warn!(topic = %topic, error = %e, "resubscribe topic dari disk gagal"),
        }
    }
    (docs, feeds)
}

/// Seluruh endpoint_id kontak yang dikenal (minus diri sendiri) — bootstrap dial gossip.
async fn known_contact_ids(node: &Node) -> Vec<EndpointId> {
    let mut store = node.contacts.lock().await;
    store
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.endpoint_id != node.self_id)
        .filter_map(|c| c.endpoint_id.parse().ok())
        .collect()
}

/// Interval pemeriksaan kesehatan gossip. Sengaja jauh lebih longgar dari tick maintenance
/// 60s: tiap rejoin men-dial kontak, jadi ini tak boleh agresif. Dua tick (10 menit) tetap
/// menjamin pemulihan otomatis, dibanding harus menunggu restart daemon manual.
const GOSSIP_HEALTH_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Batas peer yang di-dial per topic per tick — jaga fan-out tetap terbatas walau direktori besar.
const GOSSIP_HEALTH_DIAL_CAP: usize = 20;

/// Budget SATU probe hantu, menyelubungi connect + ping sekaligus (bukan dua timeout
/// berurutan — itu diam-diam menjadikan budget per peer dua kali lipat dan memperpanjang
/// tick sampai menit-menitan di direktori besar).
const GHOST_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// Probe serentak maksimum per tick. Satu probe per PEER (bukan per topic) — peer yang sama
/// muncul di puluhan topic, dan menyiksanya sekali sudah cukup untuk semuanya.
const GHOST_PROBE_CONCURRENCY: usize = 8;
/// Berapa tick berturut-turut sebuah peer harus bisu sebelum dicabut. DUA, bukan satu:
/// vonis di sini berbiaya fungsional (lihat docblock), sementara satu dial gagal bukan bukti
/// kematian — reachability P2P asimetris (peer inbound-only di balik CGNAT hidup sempurna dan
/// gossip-nya mengalir, tapi dial BALIK kita bisa gagal). Dua tick = ~10 menit bisu.
const GHOST_STRIKES_UNTUK_MATI: u8 = 2;
/// Pin yang keepalive-nya sukses lebih baru dari ini dianggap hidup tanpa perlu di-probe.
/// `spawn_pin_keepalive` sudah memegang koneksi + ping tiap 20 detik; mengabaikan buktinya
/// lalu memvonis mati dari dial sendiri bisa melahirkan kontradiksi terbuka — `/pins/status`
/// bilang `connected:true` sementara presence bilang offline.
const PIN_LIVENESS_FRESH_MS: i64 = 60_000;

/// Buang peer yang tercatat online padahal sudah tak menjawab apa pun.
///
/// `presence_down` cuma dipicu `NeighborDown` dari iroh-gossip, dan event itu TIDAK dijamin
/// datang: kalau proses lawan dibunuh, `neighbor_down` di sisi yang hidup bisa tetap 0 —
/// entri presence-nya bertahan tanpa batas. Di sini kebenarannya diuji dengan
/// alat yang sama seperti pin keepalive (dial PING_ALPN + "pong"), lalu entri yang bohong
/// dicabut dari SEMUA topic sekaligus.
///
/// **Kenapa hati-hati sekali untuk sesuatu yang "cuma angka".** `online_peers` BUKAN cuma
/// tampilan: `doc.rs` `join_doc` melewati catch-up ke peer yang tak ada di sana, `resync_topic`
/// memakainya sebagai daftar target, dan FE menandai kontak offline. Salah mencabut satu peer
/// berarti pesan DChat-nya tak ditarik saat percakapan dibuka. Karena itu vonisnya butuh dua
/// tick bisu berturut-turut, dan bukti liveness yang sudah dipegang proses ini (pin keepalive)
/// dihormati alih-alih diuji ulang.
///
/// `strikes` dimiliki pemanggil (hidup lintas tick); peer yang menjawab dihapus dari sana.
async fn reap_ghost_presence(node: &Node, strikes: &mut std::collections::HashMap<String, u8>) {
    let mulai_tick = now_ms();
    let kandidat: Vec<String> = node.online_peer_ids().await;
    if kandidat.is_empty() {
        strikes.clear();
        return;
    }
    // Peer yang keepalive pin-nya baru saja sukses tak perlu diganggu sama sekali.
    let pin_segar: std::collections::HashSet<String> = {
        let batas = now_ms() - PIN_LIVENESS_FRESH_MS;
        let links = node.pinned_links.lock().await;
        links
            .iter()
            .filter(|(_, l)| l.connected && l.last_ok >= batas)
            .map(|(id, _)| id.clone())
            .collect()
    };

    let mut mati: Vec<EndpointId> = Vec::new();
    for chunk in kandidat.chunks(GHOST_PROBE_CONCURRENCY) {
        let mut tugas = Vec::with_capacity(chunk.len());
        for raw in chunk {
            let Ok(id) = raw.parse::<EndpointId>() else {
                continue;
            };
            if pin_segar.contains(raw) {
                strikes.remove(raw);
                continue;
            }
            let n = node.clone();
            tugas.push(tokio::spawn(async move {
                let probe = async {
                    match n.endpoint.connect(id, PING_ALPN).await {
                        Ok(conn) => ping_conn(&conn).await,
                        Err(_) => false,
                    }
                };
                let hidup = matches!(
                    tokio::time::timeout(GHOST_PROBE_TIMEOUT, probe).await,
                    Ok(true)
                );
                (id, hidup)
            }));
        }
        for t in tugas {
            let Ok((id, hidup)) = t.await else { continue };
            let kunci = id.to_string();
            // Probe PING_ALPN ini toh sudah jalan tiap 5 menit — hasilnya bukti liveness
            // gratis, tinggal dicatat.
            if hidup {
                crate::liveness::mark_alive(node, &kunci).await;
                strikes.remove(&kunci);
                continue;
            }
            // SENGAJA TIDAK `mark_fail` di sini. Kandidat reaper adalah peer yang menurut
            // gossip SEDANG online — dial balik yang gagal ke situ justru kasus reachability
            // asimetris yang reaper sendiri hormati dgn dua strike (lihat docblock). Kalau
            // kegagalan ini ikut menaikkan fail_streak, peer inbound-only akan selalu punya
            // streak penuh, dan begitu reaper akhirnya mencabutnya dari `online_peers`,
            // escape hatch `online` hilang → ia tersembunyi di detik yang sama.
            let n = strikes.entry(kunci).or_insert(0);
            *n = n.saturating_add(1);
            if *n >= GHOST_STRIKES_UNTUK_MATI {
                mati.push(id);
            }
        }
    }
    // Peer yang sudah tak online lagi (dicabut jalur lain) tak perlu diingat striknya.
    strikes.retain(|id, _| kandidat.contains(id));

    if mati.is_empty() {
        return;
    }
    // Vonis dijatuhkan atas snapshot yang diambil sampai belasan detik lalu. Selama probe
    // berjalan, pesan gossip dari peer itu bisa saja MASUK (`Received` → `presence_up`
    // menyegarkan stempelnya). Byte yang benar-benar sampai adalah bukti hidup yang lebih
    // kuat daripada dial keluar yang gagal — jadi siapa pun yang terlihat sesudah tick ini
    // mulai, dibebaskan. Tanpa pemeriksaan ini `presence_up` yang idempoten justru
    // menyembunyikan bukti terbaru dari reaper.
    let terlihat = node.presence_seen.lock().await;
    mati.retain(|id| terlihat.get(&id.to_string()).copied().unwrap_or(0) < mulai_tick);
    drop(terlihat);
    if mati.is_empty() {
        return;
    }
    for id in &mati {
        strikes.remove(&id.to_string());
    }
    // Cabut dari tiap topic lewat jalur presence yang sama seperti `NeighborDown`, supaya
    // SSE `presence offline` tetap terkirim ke UI (kalau tidak, kontak "online" abadi di layar).
    let topics: Vec<String> = {
        let map = node.online_peers.lock().await;
        map.keys().cloned().collect()
    };
    for id in &mati {
        for topic in &topics {
            let ada = {
                let map = node.online_peers.lock().await;
                map.get(topic)
                    .map(|s| s.contains(&id.to_string()))
                    .unwrap_or(false)
            };
            if ada {
                crate::fabric::presence_down(node, topic, *id).await;
            }
        }
    }
    warn!(
        jumlah = mati.len(),
        "gossip health: tetangga hantu dibuang (tak menjawab ping, NeighborDown tak pernah datang)"
    );
}

/// Jaring pengaman keanggotaan swarm: topic yang di-subscribe tapi NOL tetangga di-rejoin.
///
/// Menutup kasus yang tak tersentuh resubscribe-saat-boot: kedua peer hidup terus, tapi
/// keanggotaan gossip diam-diam mati (partisi jaringan, relay putus, `Lagged`, peer lawan
/// yang restart). `NeighborDown` tak pernah memicu apa pun dan bootstrap peer dibekukan
/// pada saat `subscribe`, jadi sebelum ini tak ada jalan pulih sama sekali.
/// `join_peers` idempoten di sisi iroh-gossip — aman dipanggil berulang.
pub(crate) fn spawn_gossip_health(node: Node) {
    tokio::spawn(async move {
        // Hitungan "bisu berturut-turut" per peer, hidup selama proses. Sengaja lokal di task
        // ini: tak ada pembaca lain, jadi tak perlu masuk `Node` (dan tak perlu lock).
        let mut ghost_strikes: std::collections::HashMap<String, u8> =
            std::collections::HashMap::new();
        loop {
            tokio::time::sleep(GOSSIP_HEALTH_INTERVAL).await;

            // (1) Pasang kembali langganan yang HILANG dari registry. `reader_cleanup`
            // mencabut entri saat readernya mati; tanpa langkah ini satu error transien
            // menghapus langganan itu untuk sisa umur proses, dan `feed_append` diam-diam
            // berhenti mem-broadcast. Sengaja pertama: percuma me-rejoin daftar topic kalau
            // topic-nya sendiri sudah tak ada di daftar.
            let (docs, feeds) = resubscribe_missing_topics(&node).await;
            if docs + feeds > 0 {
                warn!(docs, feeds, "gossip health: langganan hilang dipasang kembali");
            }

            // (2) Buang tetangga HANTU sebelum menilai "topic tanpa tetangga". iroh-gossip
            // tak selalu mengirim `NeighborDown` saat proses lawan mati — `neighbor_down` bisa
            // tetap 0 di kedua sisi walau kedua peer sudah mati, sehingga
            // `/presence/online` menyimpan peer mati selamanya. Akibatnya bukan cuma angka
            // yang salah: `resync_topic` dan pemilihan peer doc/catch-up memakai daftar ini,
            // jadi mereka men-dial mayat, sementara topic yang sebenarnya sepi tak pernah
            // dianggap "tanpa tetangga" dan tak pernah di-rejoin.
            reap_ghost_presence(&node, &mut ghost_strikes).await;

            // (3) Topic yang ada tapi tanpa tetangga → dial ulang bootstrap.
            let lonely: Vec<(String, iroh_gossip::api::GossipSender)> = {
                let topics = node.topics.lock().await;
                let online = node.online_peers.lock().await;
                topics
                    .iter()
                    .filter(|(t, _)| online.get(*t).map(|s| s.is_empty()).unwrap_or(true))
                    .map(|(t, (s, _, _))| (t.clone(), s.clone()))
                    .collect()
            };
            if lonely.is_empty() {
                continue;
            }

            let mut bootstrap = known_contact_ids(&node).await;
            if bootstrap.is_empty() {
                continue;
            }
            if bootstrap.len() > GOSSIP_HEALTH_DIAL_CAP {
                // Sampel acak, bukan potong dari depan: kalau direktori besar, kontak di
                // ekor daftar tetap kebagian giliran di tick-tick berikutnya.
                for i in (1..bootstrap.len()).rev() {
                    let j = (OsRng.next_u32() as usize) % (i + 1);
                    bootstrap.swap(i, j);
                }
                bootstrap.truncate(GOSSIP_HEALTH_DIAL_CAP);
            }

            for (topic, sender) in lonely {
                match sender.join_peers(bootstrap.clone()).await {
                    Ok(_) => info!(
                        topic = %topic,
                        peers_dialed = bootstrap.len(),
                        "gossip health: rejoin topic tanpa tetangga"
                    ),
                    Err(e) => {
                        warn!(topic = %topic, error = %e, "gossip health: rejoin gagal")
                    }
                }
            }
        }
    });
}

const BOOTSTRAP_CONCURRENCY: usize = 10;
const BOOTSTRAP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const BOOTSTRAP_WALL_CLOCK_BUDGET: Duration = Duration::from_secs(120);

#[derive(serde::Deserialize)]
struct PresenceCandidate {
    endpoint_id: String,
}

/// Jalan SEKALI (bukan loop selamanya) — cuma kalau node ini baru pertama kali
/// online (belum punya kontak peer sama sekali). Cari kandidat online lewat
/// presence CF KV (`GET {presence_url}/presence/list`), lalu connect+sync BENERAN
/// (protokol `sync_contacts_with_peer` yang sudah ada, CRDT merge dua arah) ke
/// sampai 10 kandidat sekaligus paralel — KV cuma jembatan nemuin kandidat, data
/// kontak sendiri menyebar lewat sync desentralisasi asli, bukan ditulis mentah
/// dari KV. Kandidat yang jauh lebih lambat dari yang lain (dan masih ada sisa
/// kandidat lain) di-abort & diganti — kalau kandidat online <10, jalan semua apa
/// adanya tanpa swap (jaringan lagi sepi).
pub(crate) fn spawn_directory_bootstrap(node: Node) {
    tokio::spawn(async move {
        let already_known = {
            let mut store = node.contacts.lock().await;
            store
                .list()
                .unwrap_or_default()
                .into_iter()
                .any(|c| c.endpoint_id != node.self_id)
        };
        if already_known {
            return; // sudah pernah bootstrap (atau kontak ditambah manual) — skip.
        }

        // Toleransi race boot (EVENT-DRIVEN): di fresh container `p2pd` spawn task ini dalam
        // hitungan detik, tapi `config.json` baru ditulis Laravel (`writeDaemonConfig()`) belasan
        // s/d RATUSAN detik kemudian (race non-deterministik, bergantung beban boot Laravel/
        // Octane/migrate — di uji nyata 18s vs 112/131s). Budget waktu tetap adalah taruhan buruk:
        // Kalau `return` permanen saat `presence_url` kosong di window terbatas, node yang
        // boot-nya berat TAK PERNAH bootstrap seumur proses. Sebagai gantinya: TUNGGU event `config_ready`
        // (di-notify Laravel via `POST /config/nickname/refresh` PERSIS setelah config ditulis)
        // ATAU poll `PRESENCE_RETRY_INTERVAL` sbg jaring lost-wakeup — TANPA batas waktu, jadi
        // seberapa lama pun config telat tetap kekejar (mirip loop heartbeat).
        // Trade-off: kalau presence GENUINELY tak dikonfigurasi (presence_url kosong permanen) +
        // ContactStore kosong, loop poll 5s jalan terus (murni `Settings::load` disk-read, nol
        // network) — konsisten pola heartbeat, bukan mekanisme asing.
        let url = loop {
            let cfg = Settings::load(&node.config_path);
            if let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) {
                break url;
            }
            // ContactStore keburu terisi di tengah tunggu (jembatan mDNS/manual) → bootstrap
            // via presence jadi moot, self-cancel (kontak sudah datang lewat jalur lain).
            let still_empty = {
                let mut store = node.contacts.lock().await;
                !store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .any(|c| c.endpoint_id != node.self_id)
            };
            if !still_empty {
                return;
            }
            tokio::select! {
                _ = node.config_ready.notified() => {}
                _ = tokio::time::sleep(PRESENCE_RETRY_INTERVAL) => {}
            }
        };

        let client = reqwest::Client::new();
        let candidates: Vec<String> = match client.get(format!("{url}/presence/list")).send().await
        {
            Ok(resp) => resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("candidates").cloned())
                .and_then(|v| serde_json::from_value::<Vec<PresenceCandidate>>(v).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.endpoint_id)
                .filter(|id| id != &node.self_id)
                .collect(),
            Err(e) => {
                warn!(error = %e, "bootstrap direktori: gagal ambil kandidat presence");
                return;
            }
        };
        if candidates.is_empty() {
            return;
        }

        fn spawn_candidate(
            set: &mut tokio::task::JoinSet<(String, Result<Duration, ()>)>,
            inflight: &mut std::collections::HashMap<String, (tokio::time::Instant, tokio::task::AbortHandle)>,
            node: &Node,
            id: String,
        ) {
            let node = node.clone();
            let id_for_task = id.clone();
            let started = tokio::time::Instant::now();
            let handle = set.spawn(async move {
                let peer = match id_for_task.parse() {
                    Ok(p) => p,
                    Err(_) => return (id_for_task, Err(())),
                };
                let res = tokio::time::timeout(
                    BOOTSTRAP_CONNECT_TIMEOUT,
                    crate::contacts::sync_contacts_with_peer(&node, peer),
                )
                .await;
                match res {
                    Ok(Ok(_bytes)) => (id_for_task, Ok(started.elapsed())),
                    _ => (id_for_task, Err(())),
                }
            });
            inflight.insert(id, (started, handle));
        }

        let deadline = tokio::time::Instant::now() + BOOTSTRAP_WALL_CLOCK_BUDGET;
        let mut pool: std::collections::VecDeque<String> = candidates.into_iter().collect();
        let mut set: tokio::task::JoinSet<(String, Result<Duration, ()>)> =
            tokio::task::JoinSet::new();
        let mut inflight: std::collections::HashMap<
            String,
            (tokio::time::Instant, tokio::task::AbortHandle),
        > = std::collections::HashMap::new();
        let mut completed: Vec<Duration> = Vec::new();

        for _ in 0..BOOTSTRAP_CONCURRENCY {
            let Some(id) = pool.pop_front() else { break };
            spawn_candidate(&mut set, &mut inflight, &node, id);
        }

        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        loop {
            if set.is_empty() || tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::select! {
                joined = set.join_next() => {
                    let Some(Ok((id, res))) = joined else { continue };
                    inflight.remove(&id);
                    if let Ok(elapsed) = res {
                        completed.push(elapsed);
                    }
                    if let Some(next) = pool.pop_front() {
                        spawn_candidate(&mut set, &mut inflight, &node, next);
                    }
                }
                _ = ticker.tick() => {
                    // Kandidat yang lagi jalan jauh lebih lambat dari yang sudah
                    // selesai (>3x median) & masih ada sisa pool → abort beneran,
                    // ganti kandidat baru. Butuh minimal 3 sample pembanding biar
                    // median tak liar.
                    if completed.len() < 3 || pool.is_empty() {
                        continue;
                    }
                    let mut sorted = completed.clone();
                    sorted.sort();
                    let threshold = sorted[sorted.len() / 2] * 3;
                    let stragglers: Vec<String> = inflight
                        .iter()
                        .filter(|(_, (started, _))| started.elapsed() > threshold)
                        .map(|(id, _)| id.clone())
                        .collect();
                    for id in stragglers {
                        if pool.is_empty() {
                            break;
                        }
                        if let Some((_, handle)) = inflight.remove(&id) {
                            handle.abort();
                        }
                        if let Some(next) = pool.pop_front() {
                            spawn_candidate(&mut set, &mut inflight, &node, next);
                        }
                    }
                }
            }
        }
        let synced = completed.len();
        set.abort_all();

        tracing::info!(
            synced,
            "bootstrap direktori awal selesai — kontak akan terus menyebar lewat tick maintenance"
        );
    });
}

/// Window dedup dial jembatan mDNS — `DiscoveryEvent::Discovered` bisa menyala berulang
/// (mDNS re-announce periodik); tanpa ini tiap re-announce jadi dial ulang. 5 menit cukup
/// jarang tanpa menahan re-sync wajar kalau peer benar-benar baru muncul lagi nanti.
const MDNS_REDIAL_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Batas dial jembatan mDNS yang jalan bersamaan — jaga-jaga kalau banyak neighbor muncul
/// serempak (mis. banyak peer nyala bareng di satu LAN). Kecil: neighbor per broadcast
/// domain umumnya sedikit.
const MDNS_SYNC_CONCURRENCY: usize = 4;

/// Consumer stream mDNS (`DiscoveryEvent`) + JEMBATAN mDNS→ContactStore. Kalau consumer ini
/// cuma mengisi tabel `lan_neighbors` in-memory tanpa jembatan ini: dua peer se-LAN
/// saling lihat di `/lan/neighbors` tapi `ContactStore`-nya tetap kosong satu sama lain (tak
/// ada jembatan neighbor→kontak). Karena itu pada tiap neighbor ditemukan: (1) update `lan_neighbors`,
/// (2) picu `sync_contacts_with_peer` (CRDT merge dua arah, best-effort
/// silent-fail) → kontak LAN masuk `ContactStore` OTOMATIS, INDEPENDEN dari presence server
/// maupun race boot config (jalur discovery kedua yang disjoint dari bootstrap presence).
///
/// Anti-spam: `Discovered` bisa menyala berulang (mDNS re-announce) → dedup `MDNS_REDIAL_WINDOW`
/// (skip kalau baru saja di-dial) + skip kalau sudah jadi kontak fresh (`enc_pubkey` resolve).
/// Concurrency dibatasi `MDNS_SYNC_CONCURRENCY`. Kontak hasil jembatan ditandai **TRUSTED** —
/// bertemu via mDNS = bukti pertemuan fisik (LAN sama), salah satu bukti sah untuk trust sesuai
/// desain existence-vs-trust (sejajar QR nonce; lihat gate `via_mdns` di
/// `contacts.rs::upsert_contact` & 20-contacts-directory.md). Trust LOKAL (trust.rs), tak
/// di-CRDT-sync. Handle `mdns` DIMILIKI task ini (drop = discovery berhenti), jadi wajib
/// dipegang di sini seumur proses.
pub(crate) fn spawn_mdns_bridge(node: Node, mdns: iroh_mdns_address_lookup::MdnsAddressLookup) {
    use iroh_mdns_address_lookup::DiscoveryEvent;
    use tokio_stream::StreamExt;
    tokio::spawn(async move {
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(MDNS_SYNC_CONCURRENCY));
        let mut last_dial: std::collections::HashMap<String, tokio::time::Instant> =
            std::collections::HashMap::new();
        let mut events = mdns.subscribe().await;
        while let Some(ev) = events.next().await {
            match ev {
                DiscoveryEvent::Discovered { endpoint_info, .. } => {
                    let id = endpoint_info.endpoint_id.to_string();
                    let name = endpoint_info.data.user_data().map(|u| u.to_string());
                    node.lan_neighbors.lock().await.insert(
                        id.clone(),
                        NeighborInfo {
                            endpoint_id: id.clone(),
                            name,
                            last_seen: now_ms(),
                        },
                    );

                    if id == node.self_id {
                        continue;
                    }
                    // Announce mDNS = peer ini hidup di LAN kita SEKARANG.
                    crate::liveness::mark_alive(&node, &id).await;
                    // Bertemu via mDNS = bukti pertemuan fisik (LAN sama) → tandai TRUSTED.
                    // Sesuai desain existence-vs-trust: mDNS-neighbor SALAH SATU bukti sah utk
                    // trusted (sejajar QR nonce) — lihat contacts.rs::upsert_contact (gate via_mdns)
                    // & 20-contacts-directory.md. Guard is_trusted supaya tak nulis disk tiap mDNS
                    // re-announce; cukup sekali saat pertama ketemu. Trust LOKAL (trust.rs), bukan
                    // CRDT — tak ikut ter-broadcast ke swarm.
                    {
                        let mut trust = node.trust.lock().await;
                        if !trust.is_trusted(&id) {
                            match trust.set(&id, true) {
                                Ok(()) => info!(peer = %id, "mDNS bridge: tandai trusted (pertemuan LAN)"),
                                Err(e) => warn!(peer = %id, error = %e, "mDNS bridge: gagal set trusted"),
                            }
                        }
                    }
                    // Dedup: baru saja di-dial dalam window → skip (mDNS re-announce).
                    let now = tokio::time::Instant::now();
                    if last_dial
                        .get(&id)
                        .is_some_and(|prev| now.duration_since(*prev) < MDNS_REDIAL_WINDOW)
                    {
                        continue;
                    }
                    // Sudah jadi kontak fresh (identitas ter-resolve) → tak perlu sync ulang.
                    let already_fresh = {
                        let mut store = node.contacts.lock().await;
                        store
                            .list()
                            .unwrap_or_default()
                            .into_iter()
                            .any(|c| c.endpoint_id == id && c.enc_pubkey.is_some())
                    };
                    if already_fresh {
                        continue;
                    }
                    last_dial.insert(id.clone(), now);

                    let node2 = node.clone();
                    let sem2 = sem.clone();
                    tokio::spawn(async move {
                        let Ok(_permit) = sem2.acquire_owned().await else { return };
                        let Ok(peer) = id.parse() else {
                            warn!(peer = %id, "mDNS bridge: endpoint_id tak valid, skip");
                            return;
                        };
                        match tokio::time::timeout(
                            MAINTENANCE_CONNECT_TIMEOUT,
                            crate::contacts::sync_contacts_with_peer(&node2, peer),
                        )
                        .await
                        {
                            Ok(Ok(changed)) => info!(peer = %id, changed, "mDNS bridge: contact-sync sukses"),
                            Ok(Err(e)) => warn!(peer = %id, error = %e, "mDNS bridge: contact-sync gagal"),
                            Err(_) => warn!(peer = %id, "mDNS bridge: contact-sync timeout"),
                        }
                    });
                }
                DiscoveryEvent::Expired { endpoint_id } => {
                    node.lan_neighbors
                        .lock()
                        .await
                        .remove(&endpoint_id.to_string());
                }
                _ => {}
            }
        }
    });
}

/// Interval discovery direktori periodik — SENGAJA jauh lebih jarang dari tick
/// maintenance (60s) & heartbeat (1 jam): ini bukan keep-alive/refresh kontak yang
/// SUDAH dikenal (itu tugas `spawn_maintenance`), tapi jaring untuk MENEMUKAN kontak
/// BARU yang muncul di pool presence tapi belum pernah dikenal node ini — kebutuhan
/// yang jarang berubah, jadi 6 jam sudah cukup responsif tanpa jadi beban. Rasionale
/// "jangan dial semua kandidat tiap tick" (docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md
/// §2b) tetap dihormati lewat interval longgar + batch kecil `DISCOVERY_NEW_BATCH`,
/// bukan cuma soal kuota presence (self-host mungkin tak berkuota ketat seperti CF KV).
const DIRECTORY_DISCOVERY_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Batas jumlah kandidat presence BARU (belum ada di `ContactStore`) yang di-dial per
/// tick discovery — kecil sengaja: sekali kenal satu peer dari cluster lain, seluruh
/// direktori cluster itu ikut menyebar transitif lewat contact-sync CRDT (tick
/// maintenance), jadi tak perlu dial banyak sekaligus. Membatasi ledakan dial kalau
/// pool presence tiba-tiba membesar (mis. ratusan online) — konsisten prinsip §2b.
const DISCOVERY_NEW_BATCH: usize = 5;

/// Jalan PERIODIK (loop, tiap `DIRECTORY_DISCOVERY_INTERVAL`) — melengkapi
/// `spawn_directory_bootstrap` yang cuma sekali di awal saat `ContactStore` kosong.
/// Masalah yang dijawab: kalau node yang sudah kenal SESEORANG (lewat mDNS/add manual/bootstrap)
/// berhenti selamanya mencoba presence, dua cluster yang berbagi
/// `presence_url` sama tapi tak pernah saling dial (mis. peer LAN yang keburu kenal via
/// mDNS vs peer di pool presence yang sama) tak pernah bertemu. Tiap tick:
/// 1. Skip kalau `ContactStore` kosong — itu ranah `spawn_directory_bootstrap` (hindari
///    duplikasi kerja); discovery ini fokus kasus "sudah ada kontak tapi mungkin ada
///    kandidat presence baru yang belum dikenal".
/// 2. `GET {presence_url}/presence/list`, filter kandidat yang BELUM ada di `ContactStore`
///    (bukan filter expired — itu tugas `spawn_maintenance`) & bukan diri sendiri.
/// 3. Dial paling banyak `DISCOVERY_NEW_BATCH` kandidat baru via `sync_bounded` (CRDT
///    merge dua arah yang sama) — bukan dial-semua-kandidat-baru sekaligus. Sisanya
///    (kalau ada) menyebar transitif lewat tick maintenance / tick discovery berikutnya.
/// Buta domain: presence cuma jembatan nemu `endpoint_id`, data kontak murni hasil sync.
pub(crate) fn spawn_directory_discovery(node: Node) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            tokio::time::sleep(DIRECTORY_DISCOVERY_INTERVAL).await;

            // Known set + apakah kosong — satu kali lock.
            let (known, is_empty): (std::collections::BTreeSet<String>, bool) = {
                let mut store = node.contacts.lock().await;
                let ids: std::collections::BTreeSet<String> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.endpoint_id != node.self_id)
                    .map(|c| c.endpoint_id)
                    .collect();
                let empty = ids.is_empty();
                (ids, empty)
            };
            if is_empty {
                continue; // ContactStore kosong → biar spawn_directory_bootstrap yang tangani.
            }

            let cfg = Settings::load(&node.config_path);
            let Some(url) = cfg.presence_url.filter(|s| !s.is_empty()) else {
                continue; // presence tak dikonfigurasi.
            };

            let new_candidates: Vec<String> =
                match client.get(format!("{url}/presence/list")).send().await {
                    Ok(resp) => resp
                        .json::<serde_json::Value>()
                        .await
                        .ok()
                        .and_then(|v| v.get("candidates").cloned())
                        .and_then(|v| serde_json::from_value::<Vec<PresenceCandidate>>(v).ok())
                        .unwrap_or_default()
                        .into_iter()
                        .map(|c| c.endpoint_id)
                        .filter(|id| id != &node.self_id && !known.contains(id))
                        .take(DISCOVERY_NEW_BATCH)
                        .collect(),
                    Err(e) => {
                        warn!(error = %e, "discovery direktori: gagal ambil kandidat presence");
                        continue;
                    }
                };

            if new_candidates.is_empty() {
                continue; // tak ada kandidat baru — semua yang online sudah dikenal.
            }
            info!(
                baru = new_candidates.len(),
                "tick discovery direktori: dial kandidat presence baru"
            );
            sync_bounded(&node, new_candidates).await;
        }
    });
}
