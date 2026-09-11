//! Fabric generik: `TopicMode` subscribe/reader + presence + SSE `/events`. Reader
//! bercabang HANYA by `TopicMode` — tak pernah tahu domain payload. Pubsub ephemeral
//! (`/topics/*`) meneruskan bytes mentah (base64) ke SSE.

use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
    response::IntoResponse,
    Json,
};
use bytes::Bytes;
use iroh::EndpointId;
use iroh_gossip::api::{Event as GossipEvt, GossipReceiver};
use rand_core::{OsRng, RngCore};
use serde::Deserialize;
use serde_json::json;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tracing::{debug, info, warn};

use crate::state::{Node, TopicMember, TopicMode};
use crate::util::{b64_decode, b64_encode, bad_request, emit, parse_topic};

/// Subscribe idempoten ke `topic_hex` dengan `mode`. Satu topic hanya boleh satu mode
/// seumur hidup proses (ditegakkan di sini). `true` = sudah tersubscribe sebelumnya.
pub(crate) async fn ensure_subscribed(
    node: &Node,
    topic_hex: &str,
    mode: TopicMode,
    bootstrap: Vec<EndpointId>,
) -> Result<bool> {
    let topic_id = parse_topic(topic_hex).context("topic bukan 32-byte hex")?;

    // guard #1 sebelum subscribe.
    let existing = {
        let t = node.topics.lock().await;
        match t.get(topic_hex) {
            Some((s, m, _)) if *m == mode => Some(s.clone()),
            Some((_, m, _)) => bail!("topic sudah dipakai mode {m:?}, tak bisa jadi {mode:?}"),
            None => None,
        }
    };
    // Sudah tersubscribe — tapi JANGAN pulang sebagai no-op senyap kalau pemanggil membawa
    // bootstrap. Pulang begitu saja separuh dari kebuntuan pasca-restart: pembeli yang
    // masih hidup memanggil `catalog:catch-up --peer=penjual` berkali-kali, tiap kali kena
    // guard ini dan TIDAK PERNAH men-dial ulang penjual; sementara penjual (yang baru
    // restart) subscribe TANPA bootstrap karena ia memang dirancang jadi pihak YANG DI-DIAL
    // (lihat docblock `CatalogPublishService`). Hasilnya kedua sisi sama-sama menunggu
    // dial dari lawan → keanggotaan swarm tak pernah terbentuk lagi walau keduanya
    // "tersubscribe". `join_peers` idempoten, aman dipanggil tiap catch-up.
    if let Some(sender) = existing {
        refresh_existing(node, &sender, topic_hex, mode, &bootstrap).await;
        return Ok(true);
    }

    let (sender, receiver) = node
        .gossip
        .subscribe(topic_id, bootstrap.clone())
        .await
        .context("subscribe gossip")?
        .split();

    // guard #2 (race): kunci ulang, cek lagi sebelum insert; jangan spawn reader ganda.
    let generation = node.topic_gen.fetch_add(1, Ordering::Relaxed);
    let lost_race = {
        let mut t = node.topics.lock().await;
        match t.get(topic_hex) {
            Some((s, m, _)) if *m == mode => Some(s.clone()),
            Some((_, m, _)) => bail!("topic sudah dipakai mode {m:?}, tak bisa jadi {mode:?}"),
            None => {
                t.insert(topic_hex.to_string(), (sender, mode, generation));
                None
            }
        }
    };
    // Kalah balapan: pemenangnya mungkin subscribe TANPA bootstrap (mis. resubscribe-dari-disk
    // beradu dgn `POST /feed/subscribe` yang membawa `members=[penjual]`). Kalau di sini pulang
    // begitu saja, peer yang justru paling penting untuk feed itu tak pernah di-catch-up.
    if let Some(winner) = lost_race {
        refresh_existing(node, &winner, topic_hex, mode, &bootstrap).await;
        return Ok(true);
    }

    info!(topic = %topic_hex, mode = %mode.label(), peers = bootstrap.len(), "topic tersubscribe");
    // Simpan gagang pembatalnya: `POST /docs/forget` butuh cara MENGHENTIKAN reader ini, bukan
    // sekadar membuang entri `topics` — selama receiver masih dipegang task ini, iroh-gossip
    // menganggap kita masih anggota swarm dan tetap mengirimi kita snapshot.
    let handle = tokio::spawn(topic_reader(mode, topic_hex.to_string(), receiver, node.clone(), generation));
    {
        // Sisipkan HANYA kalau tak ada gagang milik generasi yang lebih baru. Tanpa syarat ini,
        // task yang ter-preempt sebelum sempat menyisipkan bisa menimpa gagang milik langganan
        // yang sudah menggantikannya.
        let mut readers = node.topic_readers.lock().await;
        match readers.get(topic_hex) {
            Some((_, g)) if *g > generation => {}
            _ => {
                readers.insert(topic_hex.to_string(), (handle.abort_handle(), generation));
            }
        }
    }
    // Ada celah antara `topics.insert` di atas dan baris ini, dan dua hal bisa menyelinap ke
    // dalamnya. (1) `doc_forget` mencabut entri `topics` lalu memanggil `topic_readers.remove`
    // saat peta itu MASIH KOSONG — tak ada yang dibatalkan, jadi reader ini hidup terus
    // memegang receiver: iroh-gossip tetap menganggap kita anggota swarm topic yang katanya
    // sudah dilupakan, dan join berikutnya (yang tak melihat entri `topics`) memasang reader
    // KEDUA — dua reader = merge & emit ganda untuk tiap snapshot. (2) reader yang mati sangat
    // cepat menjalankan `reader_cleanup` sebelum baris di atas mendarat, meninggalkan gagang
    // basi yang menunjuk task mati selamanya.
    // Keduanya ditutup dengan satu pemeriksaan ulang: kalau entri `topics` bukan lagi milik
    // generasi ini, langganan ini sudah tak berlaku — batalkan readernya sekarang juga.
    {
        // Tiga keadaan, dan membedakannya penting: entri masih milik kita (lanjut normal),
        // entri sudah dipegang generasi LEBIH BARU dengan mode sama (kita memang sudah
        // tergabung — cuma bukan lewat reader ini, jadi pulang sukses), atau entrinya HILANG
        // (langganannya dibongkar — pemanggil harus tahu ia tidak tergabung).
        enum Nasib { Milik, Digantikan, Hilang }
        let nasib = {
            let t = node.topics.lock().await;
            match t.get(topic_hex) {
                Some((_, _, g)) if *g == generation => Nasib::Milik,
                Some((_, m, _)) if *m == mode => Nasib::Digantikan,
                Some(_) => Nasib::Hilang,
                None => Nasib::Hilang,
            }
        };
        if !matches!(nasib, Nasib::Milik) {
            // Cabut gagang HANYA kalau ia benar-benar milik generasi ini. Menghapus tanpa
            // syarat akan membuang gagang milik reader lain yang sedang melayani — dan reader
            // itu lalu hidup tanpa gagang, kebal terhadap `forget`.
            {
                let mut readers = node.topic_readers.lock().await;
                if matches!(readers.get(topic_hex), Some((_, g)) if *g == generation) {
                    if let Some((h, _)) = readers.remove(topic_hex) {
                        h.abort();
                    }
                }
            }
            handle.abort();
            if matches!(nasib, Nasib::Digantikan) {
                // Langganan lain dengan mode yang sama sudah menggantikan kita. Topicnya
                // BENAR-BENAR tersubscribe dan sehat — menolak join di sini akan menggagalkan
                // pemanggil tanpa alasan.
                warn!(topic = %topic_hex, generation, "reader digantikan generasi lebih baru saat dipasang — reader ini dibatalkan, langganan tetap hidup");
                return Ok(true);
            }
            warn!(topic = %topic_hex, generation, "langganan dicabut saat reader sedang dipasang — reader dibatalkan");
            // `Err`, bukan `Ok(false)`: pemanggil HARUS tahu ia tidak tergabung. Kalau `join_doc`
            // membalas `{"ok":true}` di jalur ini dan meneruskan seluruh sisa alurnya
            // untuk topic yang tak punya langganan, tulisannya tersimpan lokal tanpa
            // disiarkan sampai tick resubscribe berikutnya (5 menit).
            bail!("langganan topic dibongkar saat pemasangan reader — coba lagi");
        }
    }
    catch_up_with(node, topic_hex, mode, &bootstrap).await;
    Ok(false)
}

/// Langganan sudah ada: dial ulang bootstrap + tarik catch-up. Dipakai KEDUA guard —
/// pemanggil yang membawa bootstrap tak boleh pulang sebagai no-op senyap, lewat jalur mana pun.
async fn refresh_existing(
    node: &Node,
    sender: &iroh_gossip::api::GossipSender,
    topic: &str,
    mode: TopicMode,
    bootstrap: &[EndpointId],
) {
    if bootstrap.is_empty() {
        return;
    }
    if let Err(e) = sender.join_peers(bootstrap.to_vec()).await {
        warn!(topic = %topic, error = %e, "join_peers pada langganan yang sudah ada gagal");
    } else {
        info!(topic = %topic, peers = bootstrap.len(), "bootstrap di-dial ulang pada langganan yang sudah ada");
    }
    catch_up_with(node, topic, mode, bootstrap).await;
}

/// Batas frame kabel gossip. BUKAN angka pilihan kita: `Gossip::builder()` di `boot.rs`
/// tidak memanggil `max_message_size`, jadi iroh-gossip memakai `DEFAULT_MAX_MESSAGE_SIZE`
/// (4096, `iroh_gossip::proto`). `write_frame` menolak frame yang panjangnya >= batas itu
/// dengan `WriteError::TooLarge` — dan error tulis itu MEMBUNUH seluruh `connection_loop`
/// ke tetangga bersangkutan, bukan sekadar menjatuhkan satu pesan.
///
/// Tanpa penjagaan ini: satu `doc_put` pada percakapan yang sudah gemuk
/// (wire doc = SNAPSHOT PENUH, bukan delta) memutus gossip ke peer itu untuk SEMUA topic,
/// dan `sender.broadcast()` tetap membalas `Ok` karena ia cuma mengantre perintah — jadi
/// tak ada satu pun log yang menyala. Snapshot sedikit di atas batas 4096 byte sudah cukup
/// memutus koneksi — termasuk topic kontrol yang tak bersalah — dan koneksinya tak pulih
/// sendiri tanpa restart.
///
/// Menaikkan atapnya SENGAJA tidak dilakukan: `read_lp` menolak frame yang lebih besar dari
/// batas milik PENERIMA, jadi menaikkannya memutus kompatibilitas dengan peer versi lama.
pub(crate) const GOSSIP_WIRE_LIMIT: usize = 4096;
/// Sisakan ruang untuk amplop postcard di atas payload kita (header topic, tipe pesan,
/// metadata plumtree). Angkanya konservatif — salah-tebak ke bawah cuma memindahkan pesan
/// ke jalur ALPN, salah-tebak ke atas memutus koneksi.
pub(crate) const GOSSIP_PAYLOAD_LIMIT: usize = GOSSIP_WIRE_LIMIT - 512;

/// Berapa peer bootstrap yang boleh ditarik catch-up-nya per `ensure_subscribed`. Pemanggil
/// catch-up eksplisit membawa daftar kecil (`--peer=`), sedangkan resubscribe-dari-disk
/// membawa SELURUH kontak — batas ini yang menjaga fan-out tak meledak di direktori besar.
const CATCH_UP_PEER_CAP: usize = 8;
/// Batas dial catch-up serentak SE-PROSES (bukan per-topic). Saat boot puluhan topic
/// direhidrasi sekaligus; tanpa ini fan-out-nya perkalian topic × peer.
pub(crate) const CATCH_UP_CONCURRENCY: usize = 8;
/// Umur maksimum satu dial catch-up. `sync_with_peer` sendiri tak punya batas apa pun,
/// jadi peer offline akan menggantung selamanya — sejajar dgn `BOOTSTRAP_CONNECT_TIMEOUT`
/// dan batas dial mailbox/blob yang sudah ada.
const CATCH_UP_TIMEOUT: Duration = Duration::from_secs(15);
/// Umur maksimum percobaan tarik ULANG sesudah colekan. Lebih pendek dari `CATCH_UP_TIMEOUT`
/// dengan sengaja: percobaan pertama membayar 15 detik karena hole-punch memang butuh waktu,
/// tapi percobaan kedua ke peer yang sama sudah punya bukti bahwa ia tak menjawab — membayar
/// 15 detik lagi cuma menahan slot dial untuk informasi yang sudah dimiliki.
const RETRY_TIMEOUT: Duration = Duration::from_secs(5);
/// Berapa rantai retry colekan yang boleh jalan BERSAMAAN se-proses. Sengaja jauh lebih kecil
/// dari `CATCH_UP_CONCURRENCY` dan diambil SEBELUM-nya, supaya retry tak pernah bisa menahan
/// lebih dari sekian slot dial dan melaparkan catch-up subscribe / dorongan terarah.
pub(crate) const RETRY_CONCURRENCY: usize = 2;
/// Jeda minimum antar resync akibat `Lagged` pada satu reader.
const LAGGED_RESYNC_DEBOUNCE_MS: i64 = 30_000;

/// Tarik catch-up ALPN langsung ke peer bootstrap, TANPA menunggu `NeighborUp`.
///
/// Kalau catch-up hanya reaktif terhadap `NeighborUp`, seluruh rantai
/// `catalog:catch-up`/`license:catch-up` diam-diam bergantung pada keanggotaan swarm gossip
/// yang terbentuk. Kalau membership tak pernah terbentuk (atau sudah terbentuk sebelumnya
/// sehingga tak ada `NeighborUp` baru), perintah catch-up jadi no-op: ia subscribe, membaca
/// inventory LOKAL-nya sendiri, lalu melaporkan "semua duplicate", padahal transport
/// dial-langsung (`FEED_SYNC`/`MERGE_SYNC`) sehat.
/// Kontrak perintahnya adalah "tarik yang kurang dari peer ini", jadi tarik sungguhan.
async fn catch_up_with(node: &Node, topic: &str, mode: TopicMode, bootstrap: &[EndpointId]) {
    if mode == TopicMode::Ephemeral || bootstrap.is_empty() {
        return;
    }
    remember_topic_members(node, topic, bootstrap.iter().map(|i| i.to_string())).await;
    // Pilih peer-nya, jangan sekadar ambil delapan pertama: `known_contact_ids()` urutannya
    // deterministik, jadi memotong dari depan berarti kontak yang sama terus yang dicoba dan
    // peer yang benar-benar penting (mis. penjual di posisi ke-12) tak pernah kebagian.
    // Yang sedang online didahulukan — sisanya diacak supaya semua kebagian giliran lintas tick.
    let online = node.online_peer_ids().await;
    let mut picks: Vec<EndpointId> = bootstrap.to_vec();
    for i in (1..picks.len()).rev() {
        let j = (OsRng.next_u32() as usize) % (i + 1);
        picks.swap(i, j);
    }
    picks.sort_by_key(|id| !online.contains(&id.to_string())); // stable → online dulu
    picks.truncate(CATCH_UP_PEER_CAP);

    for id in picks {
        let n = node.clone();
        let tp = topic.to_string();
        tokio::spawn(async move {
            // Jatah se-proses: boot yang merehidrasi puluhan topic tak boleh melahirkan
            // ratusan dial serentak ke kontak yang mayoritas offline.
            let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                return;
            };
            let fut = async {
                match mode {
                    TopicMode::MergeDoc => crate::merge_sync::sync_with_peer(&n, &tp, id).await,
                    _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                }
            };
            match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                Ok(Ok(_)) => info!(topic = %tp, peer = %id, "catch-up proaktif sesudah subscribe"),
                Ok(Err(e)) => warn!(topic = %tp, peer = %id, error = %e, "catch-up proaktif gagal"),
                Err(_) => warn!(topic = %tp, peer = %id, "catch-up proaktif timeout 15s"),
            }
        });
    }
}

/// Baca event gossip satu topic → cabang HANYA by `mode`. Presence generik untuk semua.
///
/// Saat loop ini berhenti (error transport ATAU stream habis) subscription topic ini
/// SUDAH MATI, jadi ia wajib membersihkan jejaknya sendiri lewat `reader_cleanup`. Tanpa itu
/// entri `node.topics` tetap tertinggal, guard di `ensure_subscribed` lalu membalas
/// "sudah tersubscribe" selamanya tanpa pernah memasang reader baru — topic zombie yang cuma
/// bisa disembuhkan dgn restart daemon.
async fn topic_reader(
    mode: TopicMode,
    topic: String,
    mut rx: GossipReceiver,
    node: Node,
    generation: u64,
) {
    let mut last_resync_ms: i64 = 0;
    while let Some(ev) = rx.next().await {
        match ev {
            Ok(GossipEvt::Received(msg)) => {
                // Pesan yang sampai ADALAH bukti tetangga hidup — bukti yang lebih keras
                // daripada `NeighborUp`, karena byte-nya benar-benar mengalir. Node yang baru
                // restart bisa MENERIMA gossip di topic yang direhidrasi tanpa pernah
                // melihat `NeighborUp` untuk topic itu (peer lawan yang memegang keanggotaan);
                // tanpa baris ini `/topics` dan `/presence/online` melaporkan "nol tetangga"
                // sambil data mengalir normal — dan diagnosis apa pun di atas angka itu jadi
                // salah arah.
                presence_up(&node, &topic, msg.delivered_from).await;
                // Colekan, bukan muatan: ditangani di sini supaya tak pernah menyentuh
                // merge/ingest, dan supaya jalur Ephemeral tak menyodorkannya ke aplikasi.
                if crate::sentinel::is_sentinel(&msg.content) {
                    handle_sentinel(&node, &topic, mode, &msg.content, msg.delivered_from).await;
                    continue;
                }
                match mode {
                    TopicMode::Ephemeral => emit(
                        &node.events,
                        json!({ "type": "topic", "topic": topic, "payload": b64_encode(&msg.content) }),
                    ),
                    TopicMode::MergeDoc => {
                        let tk = node.keys_for_topic(&topic).await;
                        if let Err(e) =
                            crate::doc::merge_and_emit(&node, &topic, &msg.content, &tk).await
                        {
                            warn!(topic = %topic, error = %e, "merge doc gossip gagal");
                        }
                    }
                    TopicMode::AppendFeed => {
                        crate::feed::ingest_gossip(&node, &topic, &msg.content).await;
                    }
                }
            }
            Ok(GossipEvt::NeighborUp(id)) => {
                presence_up(&node, &topic, id).await;
                if mode != TopicMode::Ephemeral {
                    // Men-spawn `sync_with_peer` telanjang di sini — tanpa timeout (satu
                    // peer yang menjawab lalu diam menggantung task SELAMANYA) dan tanpa permit —
                    // menaruhnya di luar seluruh pembukuan dial. Di swarm yang ramai
                    // `NeighborUp` datang berombak, dan tiap ombak melahirkan dial tak terbatas.
                    let n = node.clone();
                    let tp = topic.clone();
                    tokio::spawn(async move {
                        let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                            return;
                        };
                        let fut = async {
                            match mode {
                                TopicMode::MergeDoc => {
                                    crate::merge_sync::sync_with_peer(&n, &tp, id).await
                                }
                                _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                            }
                        };
                        match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                            Ok(Ok(_)) => {}
                            Ok(Err(e)) => {
                                warn!(topic = %tp, peer = %id, error = %e, "catch-up sesudah NeighborUp gagal")
                            }
                            Err(_) => {
                                warn!(topic = %tp, peer = %id, "catch-up sesudah NeighborUp timeout 15s")
                            }
                        }
                    });
                }
            }
            Ok(GossipEvt::NeighborDown(id)) => presence_down(&node, &topic, id).await,
            // Receiver ketinggalan → sebagian pesan HILANG permanen dari stream ini.
            // Menyenyapkannya (`Ok(_) => {}`) membuat feed/doc diam-diam kehilangan event tanpa
            // jejak; di sini ditarik ulang dari tetangga yang ada lewat jalur catch-up yang
            // sama dengan `NeighborUp`.
            // `Lagged` muncul justru karena reader ini tak sanggup mengikuti kanal broadcast.
            // Membalasnya dgn resync ke SEMUA tetangga (tiap task menulis ke disk) menambah
            // beban yang menyebabkannya → gampang jadi umpan balik. Debounce: satu resync per
            // `LAGGED_RESYNC_DEBOUNCE`. State-nya lokal reader ini saja, tak perlu dibagi.
            Ok(GossipEvt::Lagged) => {
                let now = crate::util::now_ms();
                if now - last_resync_ms < LAGGED_RESYNC_DEBOUNCE_MS {
                    warn!(topic = %topic, "gossip tertinggal (Lagged) — resync di-skip (debounce)");
                } else {
                    last_resync_ms = now;
                    warn!(topic = %topic, "gossip tertinggal (Lagged) — picu catch-up ulang");
                    resync_topic(&node, &topic, mode, ResyncReason::Lagged).await;
                }
            }
            Err(e) => {
                warn!(topic = %topic, error = %e, "reader topic berhenti");
                break;
            }
        }
    }
    reader_cleanup(&node, &topic, generation).await;
}

/// Catat peer yang berkepentingan pada sebuah topic. Dipanggil dari TIGA sisi — daftar
/// `members` saat subscribe, `remote_id()` koneksi ALPN yang masuk, dan penulis yang
/// colekan sentinel-nya kita tarik. Lihat `topic_members` di `state.rs` untuk kenapa satu
/// sumber saja tak cukup.
pub(crate) async fn remember_topic_members(
    node: &Node,
    topic: &str,
    peers: impl Iterator<Item = String>,
) {
    remember_topic_members_from(node, topic, peers, MemberSource::App).await;
}

/// Dari mana sebuah keanggotaan diketahui — dan karenanya seberapa jauh ia boleh dipercaya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberSource {
    /// Didaftarkan APLIKASI saat subscribe (`POST /docs`, `/feed/subscribe`) atau bootstrap
    /// catch-up. Ini pengetahuan kita sendiri, bukan klaim peer.
    App,
    /// Peer yang mendaftarkan dirinya sendiri lewat koneksi ALPN masuk atau lewat colekan.
    /// Cukup untuk jadi SASARAN dorongan, TIDAK cukup jadi dasar men-dial pihak ketiga:
    /// siapa pun yang tahu id topic bisa membuka koneksi merge-sync dan masuk ke sini.
    Wire,
}

pub(crate) async fn remember_topic_members_from(
    node: &Node,
    topic: &str,
    peers: impl Iterator<Item = String>,
    source: MemberSource,
) {
    let now = crate::util::now_ms();
    let mut m = node.topic_members.lock().await;
    let e = m.entry(topic.to_string()).or_default();
    for id in peers {
        let entri = e.entry(id).or_insert(TopicMember {
            last_seen: now,
            tepercaya: false,
        });
        entri.last_seen = now;
        // Sekali tepercaya tetap tepercaya: peer yang aplikasi sendiri sebutkan tak boleh
        // "diturunkan" oleh koneksi masuk berikutnya.
        entri.tepercaya |= source == MemberSource::App;
    }
    // Pangkas yang paling lama tak terdengar. Sebelum sentinel, daftar ini tumbuh pelan
    // (hanya dari `members` + koneksi ALPN masuk); sesudahnya ia bisa memuat seluruh swarm.
    // Yang TEPERCAYA dilindungi lebih dulu — kalau tidak, 64 identitas sekali pakai dari
    // koneksi ALPN cukup untuk mengusir pembeli/penerbit diam yang justru jadi alasan daftar
    // ini ada, dan itu menghidupkan kembali "offer final tak sampai" lewat pintu baru.
    while e.len() > TOPIC_MEMBERS_CAP {
        let korban = e
            .iter()
            .min_by_key(|(_, v)| (v.tepercaya, v.last_seen))
            .map(|(k, _)| k.clone());
        let Some(korban) = korban else { break };
        e.remove(&korban);
    }
}

/// Berapa peer yang diingat per topic. Melewati ini, yang paling lama tak terdengar dibuang.
const TOPIC_MEMBERS_CAP: usize = 64;

/// Terima colekan gossip: putuskan perlu-tidaknya menarik, lalu tarik dari PENULIS-nya.
///
/// Ini kebalikan dari dorongan terarah: yang merambat ke seluruh swarm cuma ~190 byte, dan
/// muatannya ditarik satu-satu. Tiga hal yang menahan agar N-1 penerima tak menyerbu satu
/// penulis berbarengan: dedupe generasi + debounce (`SentinelState`), jitter acak, dan jatah
/// dial `catch_up_slots` yang dipakai bersama semua pemicu lain.
async fn handle_sentinel(
    node: &Node,
    topic: &str,
    mode: TopicMode,
    content: &[u8],
    delivered_from: EndpointId,
) {
    let smode = match mode {
        TopicMode::MergeDoc => crate::sentinel::SentinelMode::Doc,
        TopicMode::AppendFeed => crate::sentinel::SentinelMode::Feed,
        // Ephemeral tak punya jalur tarik sama sekali. Yang penting di sini: colekan itu
        // BERHENTI, tak diteruskan ke `/events` sebagai payload aplikasi.
        TopicMode::Ephemeral => return,
    };
    let now = crate::util::now_ms();
    let Some(s) = crate::sentinel::parse(content, smode, topic, now) else {
        // Penolakan yang senyap total pernah memakan waktu berhari-hari di repo ini. Yang
        // paling licik di sini: jam yang meleset >60 detik membuat SELURUH colekan sebuah
        // mesin dibuang oleh semua peer, dan gejalanya identik dgn "gossip sehat, data tak
        // sampai".
        debug!(topic = %topic, "colekan ditolak (bentuk/mode/topic/umur tak cocok)");
        return;
    };
    if s.f == node.self_id {
        return; // colekan sendiri yang memantul kembali
    }
    // Gerbang kenal: sentinel TAK ditandatangani, dan `f` menunjuk siapa yang akan kita dial —
    // termasuk pihak ketiga. Sumber yang boleh dipercaya di sini sengaja TIDAK termasuk peer
    // yang mendaftarkan dirinya sendiri lewat koneksi ALPN masuk (`MemberSource::Wire`):
    // siapa pun yang tahu id topic bisa melakukan itu, dan sesudahnya colekannya lolos.
    // Yang tersisa: kontak dikenal, anggota yang didaftarkan APLIKASI saat subscribe, atau
    // tetangga gossip yang sedang online di topic ini.
    //
    // Ketiganya WAJIB statement terpisah, bukan satu rantai `||`. Temporary di dalam satu
    // `let` hidup sampai TITIK KOMA, jadi versi berantai memegang `contacts` DAN
    // `topic_members` selagi menunggu `online_peers` — urutan `topic_members → online_peers`,
    // persis KEBALIKAN dari `resync_topic` yang mengunci `online_peers → topic_members`.
    // Itu ABBA: satu colekan dari peer yang bukan kontak & bukan anggota tepercaya (jalur
    // rutin untuk tetangga gossip, sebab `||` baru sampai ke cabang ketiga di situ) beradu
    // dengan satu `resync_topic` → keduanya menggantung permanen, dan seluruh fabric ikut
    // mati karena dua mutex itu dilewati hampir semua jalur.
    let kontak_dikenal = node.contacts.lock().await.is_known(&s.f);
    let anggota_tepercaya = !kontak_dikenal
        && node
            .topic_members
            .lock()
            .await
            .get(topic)
            .is_some_and(|m| m.get(&s.f).is_some_and(|e| e.tepercaya));
    let tetangga_daring = !kontak_dikenal
        && !anggota_tepercaya
        && node
            .online_peers
            .lock()
            .await
            .get(topic)
            .is_some_and(|p| p.contains(&s.f));
    let dikenal = kontak_dikenal || anggota_tepercaya || tetangga_daring;
    if !dikenal {
        debug!(topic = %topic, from = %s.f, "colekan ditolak (penulis tak dikenal)");
        return;
    }
    let keputusan = node
        .sentinel
        .lock()
        .await
        .decide_pull(topic, &s.f, &s.g, now);
    let tunda = match keputusan {
        crate::sentinel::PullDecision::Sekarang => 0u64,
        // TIDAK dibuang: yang tertahan debounce dijadwalkan. Kalau ia dibuang, tulisan
        // TERAKHIR sebelum hening bisa tak pernah merambat — tak ada anti-entropy periodik
        // yang akan menambalnya, dan justru tulisan terakhir itu yang paling terlihat.
        crate::sentinel::PullDecision::Nanti(ms) => ms,
        crate::sentinel::PullDecision::Lewati => return,
    };
    let Ok(peer) = s.f.parse::<EndpointId>() else {
        return;
    };
    // Penulisnya dicatat supaya SAAT GILIRAN KITA menulis muatan kebesaran, ia jadi sasaran
    // dorongan terarah — tapi sebagai anggota `Wire` (tak tepercaya untuk gerbang di atas),
    // sebab colekan ini sendiri belum membuktikan apa pun. `presence_up` sengaja TIDAK
    // dipanggil: `online_peers` berarti "tetangga gossip", dan penulis belum tentu tetangga
    // langsung — mencampurnya meracuni `/presence/online` dan penyapu hantu.
    remember_topic_members_from(node, topic, std::iter::once(s.f.clone()), MemberSource::Wire).await;

    let n = node.clone();
    let tp = topic.to_string();
    let from = s.f.clone();
    let pengantar = delivered_from.to_string();
    let mut gen = s.g.clone();
    tokio::spawn(async move {
        if tunda > 0 {
            // Tunggu jadwal, lalu minta izin mulai. Ember token yang kosong menjawab
            // "tunggu lagi", BUKAN "batal" — colekan tak boleh hilang di lapis mana pun.
            let mut sisa = tunda;
            loop {
                tokio::time::sleep(Duration::from_millis(sisa)).await;
                let lanjut = n.sentinel.lock().await.lanjutkan_tertunda(
                    &tp,
                    &from,
                    &gen,
                    crate::util::now_ms(),
                );
                match lanjut {
                    crate::sentinel::LanjutTarik::Mulai(g) => {
                        gen = g;
                        break;
                    }
                    crate::sentinel::LanjutTarik::Tunggu(ms) => sisa = ms,
                }
            }
        }

        let mut percobaan = 0usize;
        // Plafon SEUMUR RANTAI, tak pernah direset oleh `RencanaUlang` maupun `sukses_tarik`.
        // Tanpanya rantai bisa disegarkan tanpa batas: cabang "generasi lebih baru" dan jalur
        // sukses sama-sama mengembalikan `percobaan = 0`, dan percobaan ke-0 itu melewati
        // `retry_slots`, memakai timeout penuh 15 detik, DAN tak menagih token (token cuma
        // ditagih saat rantai DIMULAI). Colekan tak ditandatangani, jadi siapa pun yang lolos
        // gerbang kenal cukup menyiarkan generasi baru terus-menerus untuk membuat kita
        // men-dial peer yang ia sebut, gratis dan tanpa akhir. Sesudah plafon: rantai dilepas,
        // dan colekan BERIKUTNYA memulai rantai baru — yang kali ini membayar token lagi.
        const PUTARAN_MAKS: usize = 16;
        let mut putaran = 0usize;
        loop {
            putaran += 1;
            if putaran > PUTARAN_MAKS {
                n.sentinel.lock().await.lepaskan(&tp, &from);
                warn!(topic = %tp, from = %from, putaran = PUTARAN_MAKS, "rantai colekan mencapai plafon putaran — dilepas");
                break;
            }
            // Percobaan terakhir dialihkan ke peer LAIN. Menggedor penulis yang mati tak bisa
            // berhasil menurut konstruksi; yang punya peluang adalah peer yang sudah memegang
            // muatannya — dan di kasus yang melahirkan fitur ini (rantai 8 peer) ia pasti ada.
            let sasaran = if percobaan >= crate::sentinel::PERCOBAAN_PEER_LAIN {
                match pilih_peer_lain(&n, &tp, &from, &pengantar).await {
                    Some(p) => p,
                    None => {
                        // `lepaskan`, BUKAN `sukses_tarik`: yang terakhir MEMPERTAHANKAN
                        // `inflight` kalau `pending` kebetulan memuat generasi lain, dan
                        // `inflight` yang bocor mengunci pasangan ini seumur proses.
                        n.sentinel.lock().await.lepaskan(&tp, &from);
                        warn!(topic = %tp, "tak ada peer lain untuk percobaan terakhir colekan");
                        break;
                    }
                }
            } else {
                peer
            };

            // Jitter diacak ULANG tiap percobaan: sesudah berebut permit, task-task dilepas
            // FIFO nyaris berbarengan dan retry berikutnya akan lockstep tanpa ini.
            let jitter = (OsRng.next_u32() as u64) % crate::sentinel::PULL_JITTER_MS;
            tokio::time::sleep(Duration::from_millis(jitter)).await;

            let hasil = {
                // Kelas jatah retry SENDIRI, diambil sebelum `catch_up_slots`: tanpa ini
                // rantai retry di swarm 8 bisa menahan 7 dari 8 slot selama belasan detik,
                // dan yang kelaparan justru `catch_up_with` + `resync_topic` — dua jalur yang
                // jadi jaring pengaman terakhir. `catch_up_slots` tetap jadi atap total.
                let _retry = if percobaan > 0 {
                    match n.retry_slots.clone().acquire_owned().await {
                        Ok(p) => Some(p),
                        Err(_) => {
                            n.sentinel.lock().await.lepaskan(&tp, &from);
                            break;
                        }
                    }
                } else {
                    None
                };
                let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                    n.sentinel.lock().await.lepaskan(&tp, &from);
                    break;
                };
                // Percobaan pertama pantas 15 detik (hole-punch butuh waktu); percobaan
                // berikutnya ke peer yang sama sudah tahu ia tak menjawab.
                let batas = if percobaan == 0 {
                    CATCH_UP_TIMEOUT
                } else {
                    RETRY_TIMEOUT
                };
                let fut = async {
                    match mode {
                        TopicMode::MergeDoc => {
                            crate::merge_sync::sync_with_peer(&n, &tp, sasaran).await
                        }
                        _ => crate::feed::sync_with_peer(&n, &tp, sasaran).await,
                    }
                };
                tokio::time::timeout(batas, fut).await
            };

            let galat: Option<String> = match hasil {
                Ok(Ok(_)) => None,
                Ok(Err(e)) => Some(e.to_string()),
                Err(_) => Some("timeout".to_string()),
            };

            match galat {
                None => {
                    info!(topic = %tp, peer = %sasaran, percobaan, "tarik muatan sesudah colekan sentinel");
                    // Generasi yang menyusul selagi kita menarik WAJIB diputar sekali lagi:
                    // colekan itu bisa mewakili tulisan yang mendarat sesudah snapshot tadi.
                    match n.sentinel.lock().await.sukses_tarik(&tp, &from, &gen) {
                        Some(g) => {
                            gen = g;
                            percobaan = 0;
                        }
                        None => break,
                    }
                    tokio::time::sleep(Duration::from_millis(
                        crate::sentinel::PULL_DEBOUNCE_MS as u64,
                    ))
                    .await;
                }
                Some(e) => {
                    warn!(topic = %tp, peer = %sasaran, percobaan, error = %e, "tarik sesudah colekan gagal");
                    let rencana =
                        n.sentinel
                            .lock()
                            .await
                            .gagal_tarik(&tp, &from, &gen, crate::util::now_ms());
                    match rencana {
                        Some(r) => {
                            gen = r.gen;
                            percobaan = r.percobaan;
                            tokio::time::sleep(Duration::from_millis(r.jeda_ms)).await;
                        }
                        None => break,
                    }
                }
            }
        }
    });
}

/// Peer selain penulis yang layak ditanyai muatan topic ini — sasaran percobaan terakhir.
///
/// Urutannya sengaja: `delivered_from` dulu, sebab ia sudah punya adjacency gossip dengan kita
/// (jadi dial-nya paling mungkin jadi) DAN ia terbukti memegang colekannya. Baru sesudah itu
/// tetangga online lain, lalu anggota topic yang paling belakangan terdengar.
async fn pilih_peer_lain(
    node: &Node,
    topic: &str,
    penulis: &str,
    pengantar: &str,
) -> Option<EndpointId> {
    let layak = |id: &str| id != penulis && id != node.self_id && !id.is_empty();

    if layak(pengantar) {
        if let Ok(p) = pengantar.parse::<EndpointId>() {
            return Some(p);
        }
    }
    if let Some(daring) = node.online_peers.lock().await.get(topic) {
        for id in daring.iter() {
            if layak(id) {
                if let Ok(p) = id.parse::<EndpointId>() {
                    return Some(p);
                }
            }
        }
    }
    let anggota = node.topic_members.lock().await;
    let mut kandidat: Vec<_> = anggota
        .get(topic)?
        .iter()
        .filter(|(id, _)| layak(id))
        .collect();
    kandidat.sort_by_key(|(_, v)| std::cmp::Reverse(v.last_seen));
    kandidat
        .into_iter()
        .find_map(|(id, _)| id.parse::<EndpointId>().ok())
}

/// Siarkan colekan untuk `topic` — dipanggil sisi PENULIS ketika muatannya kebesaran untuk
/// kabel gossip. Tak pernah menggantikan dorongan terarah; ia melengkapinya (colekan hanya
/// sampai kalau kanal gossip topic itu sehat, dorongan menutupi peer yang belum jadi
/// tetangga plumtree).
pub(crate) async fn broadcast_sentinel(node: &Node, topic: &str, mode: TopicMode, gen: &str) {
    let smode = match mode {
        TopicMode::MergeDoc => crate::sentinel::SentinelMode::Doc,
        TopicMode::AppendFeed => crate::sentinel::SentinelMode::Feed,
        TopicMode::Ephemeral => return,
    };
    let now = crate::util::now_ms();
    match node.sentinel.lock().await.decide_emit(topic, gen, now) {
        crate::sentinel::EmitDecision::Sekarang => {}
        // Yang tertahan rem DIJADWALKAN, bukan dibuang: tulis kedua dalam satu detik dulu tak
        // melahirkan colekan sama sekali, dan kalau tak ada tulis ketiga, perubahan itu
        // berhenti merambat — tepat pada tulisan terakhir sebelum hening.
        crate::sentinel::EmitDecision::Nanti(ms) => {
            let n = node.clone();
            let tp = topic.to_string();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                let Some(gen) = n
                    .sentinel
                    .lock()
                    .await
                    .ambil_utang_siar(&tp, crate::util::now_ms())
                else {
                    return;
                };
                kirim_sentinel(&n, &tp, smode, &gen).await;
            });
            return;
        }
        crate::sentinel::EmitDecision::Lewati => return,
    }
    kirim_sentinel(node, topic, smode, gen).await;
}

/// Siar satu colekan apa adanya. Kalau siarannya tak jadi terjadi (topic tak ada di registry,
/// mode tak cocok, atau broadcast gagal), catatan "baru saja menyiarkan" DIBATALKAN — kalau
/// tidak, jendela rem 1 detik terpakai untuk sesuatu yang tak pernah keluar dari mesin ini.
async fn kirim_sentinel(node: &Node, topic: &str, smode: crate::sentinel::SentinelMode, gen: &str) {
    let harus = match smode {
        crate::sentinel::SentinelMode::Doc => TopicMode::MergeDoc,
        crate::sentinel::SentinelMode::Feed => TopicMode::AppendFeed,
    };
    let sender = {
        let t = node.topics.lock().await;
        match t.get(topic) {
            Some((s, m, _)) if *m == harus => Some(s.clone()),
            _ => None,
        }
    };
    let Some(sender) = sender else {
        node.sentinel.lock().await.batalkan_siaran(topic);
        debug!(topic = %topic, "colekan tak disiarkan (topic tak ter-subscribe pada mode ini)");
        return;
    };
    let payload = crate::sentinel::encode(smode, topic, &node.self_id, gen, crate::util::now_ms());
    if let Err(e) = sender.broadcast(payload.into()).await {
        node.sentinel.lock().await.batalkan_siaran(topic);
        warn!(topic = %topic, error = %e, "siar colekan sentinel gagal");
    }
}

/// Kenapa sebuah resync dipicu — ikut ke log supaya `warn!`-nya tak berbohong. Tanpa field
/// ini pesannya selalu "sesudah Lagged" walau jalur dorongan & sentinel memakai fungsi yang sama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResyncReason {
    Lagged,
    /// Muatan melewati batas frame gossip → didorong terarah lewat ALPN.
    Dorongan,
}

impl ResyncReason {
    fn label(self) -> &'static str {
        match self {
            ResyncReason::Lagged => "lagged",
            ResyncReason::Dorongan => "dorongan-muatan-kebesaran",
        }
    }
}

/// Sinkronisasi ulang ke tetangga topic ini lewat ALPN, bukan lewat gossip.
///
/// Dipakai dua kali dengan alasan berbeda (`ResyncReason`):
/// 1. saat `Lagged` — jalur yang sama dengan yang dipicu `NeighborUp`, cuma sumbernya
///    presence yang sudah tercatat;
/// 2. sebagai DORONGAN TERARAH saat sebuah pesan terlalu besar untuk kabel gossip
///    (lihat `GOSSIP_PAYLOAD_LIMIT`). Namanya "resync" tapi efeknya dua arah: baik
///    `merge_sync::sync_with_peer` maupun `feed::sync_with_peer` mengirim keadaan LOKAL
///    lebih dulu dan peer me-merge-nya, jadi perubahan kita ikut terdorong. Tanpa ini,
///    melewatkan broadcast berarti penerima yang sudah tersambung dan diam tak akan pernah
///    tahu ada perubahan — tak ada satu pun pemicu catch-up di sisi penerima saat pengirim
///    menulis (`catch_up_with` hanya dipanggil saat subscribe/refresh).
///
/// Sejak ada colekan sentinel, ini BUKAN lagi satu-satunya jalur untuk muatan kebesaran —
/// tapi tetap dipertahankan sebagai sabuk pengaman: colekan hanya sampai kalau kanal gossip
/// topic ini sehat, sedangkan dorongan ini menjangkau peer yang belum jadi tetangga plumtree.
pub(crate) async fn resync_topic(node: &Node, topic: &str, mode: TopicMode, alasan: ResyncReason) {
    if mode == TopicMode::Ephemeral {
        return; // ephemeral memang tak punya catch-up — pesan hilang ya hilang.
    }
    // Sasaran = peer yang sedang online DI topic ini, DIGABUNG dgn anggota yang pernah
    // didaftarkan pemanggil. Gabungan itu yang membuat dorongan terarah tetap punya sasaran
    // pada topic yang isinya selalu melewati batas frame — di sana presence memang tak
    // pernah terisi karena tak ada lalu lintas gossip yang mengisinya.
    //
    // Yang TERBARU didahulukan, bukan urutan iterasi HashSet: dgn `take(8)` yang acak, satu
    // swarm besar membuat sasaran dorongan jadi undian tiap kali.
    let peers: Vec<EndpointId> = {
        let online = node.online_peers.lock().await;
        let members = node.topic_members.lock().await;
        let daring: Vec<String> = online.get(topic).into_iter().flatten().cloned().collect();
        let mut anggota: Vec<(String, i64)> = members
            .get(topic)
            .into_iter()
            .flatten()
            .filter(|(p, _)| !daring.contains(p))
            .map(|(p, v)| (p.clone(), v.last_seen))
            .collect();
        // Terbaru dulu, LALU diacak di antara yang sama-sama baru — murni "8 terbaru" membuat
        // peer yang jarang bicara (pembeli/penerbit diam, justru alasan daftar ini ada) tak
        // pernah kebagian giliran sama sekali begitu daftarnya panjang.
        anggota.sort_by_key(|(_, seen)| std::cmp::Reverse(*seen));
        let batas_acak = anggota.len().min(16);
        for i in (1..batas_acak).rev() {
            let j = (OsRng.next_u32() as usize) % (i + 1);
            anggota.swap(i, j);
        }
        // Tetangga gossip yang hidup didahulukan, tapi tak boleh memakan SELURUH jatah: kalau
        // tetangga online > 8, peer yang hanya ada di `topic_members` (pembeli yang tak jadi
        // tetangga plumtree — kasus pemakaian aslinya) tak akan pernah terpilih lagi.
        let jatah_daring = CATCH_UP_PEER_CAP.saturating_sub(3).min(daring.len());
        daring
            .into_iter()
            .take(jatah_daring)
            .chain(anggota.into_iter().map(|(p, _)| p))
            .filter_map(|p| p.parse().ok())
            .take(CATCH_UP_PEER_CAP)
            .collect()
    };
    for id in peers {
        let n = node.clone();
        let tp = topic.to_string();
        tokio::spawn(async move {
            // Jatah dial se-proses yang SAMA dengan catch-up — bukan semaphore kedua. Total
            // dial ALPN harus terbatas lintas semua pemicunya (boot, `NeighborUp`, dorongan,
            // colekan sentinel), kalau tidak satu burst penerbitan melahirkan ratusan dial.
            let Ok(_permit) = n.catch_up_slots.clone().acquire_owned().await else {
                return;
            };
            let fut = async {
                match mode {
                    TopicMode::MergeDoc => crate::merge_sync::sync_with_peer(&n, &tp, id).await,
                    _ => crate::feed::sync_with_peer(&n, &tp, id).await,
                }
            };
            // Tanpa batas waktu, peer yang menjawab lalu diam menggantung task ini selamanya
            // — dan ia memegang permit `catch_up_slots` selama itu, jadi satu peer bisu bisa
            // menghabiskan jatah dial seluruh proses.
            match tokio::time::timeout(CATCH_UP_TIMEOUT, fut).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    warn!(topic = %tp, peer = %id, alasan = alasan.label(), error = %e, "resync gagal")
                }
                Err(_) => {
                    warn!(topic = %tp, peer = %id, alasan = alasan.label(), "resync timeout 15s")
                }
            }
        });
    }
}

/// Reader mati = subscription topic ini mati. Buang entri `node.topics` (drop `GossipSender`
/// → iroh-gossip benar-benar meninggalkan topic, karena topic baru di-leave saat sender DAN
/// receiver sama-sama di-drop) dan bersihkan presence miliknya, supaya `ensure_subscribed`
/// berikutnya benar-benar memasang reader baru dan `/presence/online` tak menyimpan hantu.
async fn reader_cleanup(node: &Node, topic: &str, generation: u64) {
    {
        // Cabut HANYA kalau entri itu masih milik reader ini. Tanpa penjagaan generasi, reader
        // lama yang sekarat bisa mencabut langganan pengganti yang baru saja dipasang — dan
        // pemanggilnya terlanjur diberi tahu "sudah tersubscribe".
        let mut t = node.topics.lock().await;
        match t.get(topic) {
            Some((_, _, g)) if *g == generation => {
                t.remove(topic);
                let mut readers = node.topic_readers.lock().await;
                if matches!(readers.get(topic), Some((_, g)) if *g == generation) {
                    readers.remove(topic);
                }
            }
            _ => {
                warn!(topic = %topic, generation, "reader lama berhenti, langganan sudah digantikan — tak dicabut");
                return;
            }
        }
    }
    let dropped = node
        .online_peers
        .lock()
        .await
        .remove(topic)
        .unwrap_or_default();
    for peer in dropped {
        if !node.peer_online_elsewhere(topic, &peer).await {
            emit(
                &node.events,
                json!({ "type": "presence", "topic": topic, "peer": peer, "online": false }),
            );
        }
    }
    warn!(topic = %topic, "subscription topic dilepas (reader berhenti)");
}

/// Catat peer sebagai tetangga hidup di `topic`. Idempoten: SSE `presence` hanya dipancarkan
/// saat statusnya benar-benar berubah — sejak `Received` ikut memanggil ini (lihat
/// `topic_reader`), pemanggilannya jadi sering dan emit tanpa syarat akan membanjiri
/// `/events` dengan kabar yang sama berulang-ulang.
pub(crate) async fn presence_up(node: &Node, topic: &str, id: EndpointId) {
    // Stempel liveness dicatat SETIAP kali, juga saat entri sudah ada — inilah satu-satunya
    // jejak bahwa peer masih memberi kabar sesudah ia pertama kali tercatat online. Penyapu
    // hantu membacanya sebelum menjatuhkan vonis.
    node.presence_seen
        .lock()
        .await
        .insert(id.to_string(), crate::util::now_ms());
    // Bukti hidup yang PERSISTEN (presence_seen cuma in-memory). Dipanggil di luar guard
    // `online_peers` di bawah — `liveness` lock leaf. Jalur panas, tapi `mark_alive`
    // dikoalesir 30 detik per peer.
    crate::liveness::mark_alive(node, &id.to_string()).await;
    let baru = node
        .online_peers
        .lock()
        .await
        .entry(topic.to_string())
        .or_default()
        .insert(id.to_string());
    if !baru {
        return;
    }
    emit(
        &node.events,
        json!({ "type": "presence", "topic": topic, "peer": id.to_string(), "online": true }),
    );
}

pub(crate) async fn presence_down(node: &Node, topic: &str, id: EndpointId) {
    {
        let mut map = node.online_peers.lock().await;
        if let Some(peers) = map.get_mut(topic) {
            peers.remove(&id.to_string());
            if peers.is_empty() {
                map.remove(topic);
            }
        }
    }
    emit(
        &node.events,
        json!({ "type": "presence", "topic": topic, "peer": id.to_string(), "online": false }),
    );
}

/// `true` kalau `topic` sedang di-subscribe dengan `mode` tsb (gating anti-spoof sync).
pub(crate) async fn subscribed_as(node: &Node, topic: &str, mode: TopicMode) -> bool {
    matches!(node.topics.lock().await.get(topic), Some((_, m, _)) if *m == mode)
}

// --- HTTP -------------------------------------------------------------------

pub(crate) async fn events_sse(
    State(node): State<Node>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = node.events.subscribe();
    // Snapshot-on-connect: kirim frame `identity` DI DEPAN supaya subscriber baru/reconnect
    // (mis. `p2p:listen`) langsung tahu nickname-diri yang dilahirkan daemon — tanpa poll
    // HTTP. Broadcast murni tak me-replay event lama, jadi nilai awal harus diprepend di sini.
    let nickname = node.contacts.lock().await.nickname_of(&node.self_id);
    let snapshot = json!({ "type": "identity", "endpoint_id": node.self_id, "nickname": nickname });
    let head = tokio_stream::once(Ok::<Event, Infallible>(
        Event::default().data(snapshot.to_string()),
    ));
    let dropped = node.events_dropped.clone();
    let tail = BroadcastStream::new(rx)
        .map(move |msg| Ok(Event::default().data(frame_data(msg, &dropped))));
    Sse::new(head.chain(tail)).keep_alive(KeepAlive::default())
}

/// Ubah satu hasil `recv()` bus broadcast jadi isi frame SSE.
///
/// Dipisah dari `events_sse` supaya arm `Lagged` bisa diuji tanpa HTTP: membuktikannya lewat
/// jalur nyata butuh 512 event menumpuk selagi pelanggan terblokir, dan tak ada jalur kernel
/// yang bisa memancar secepat itu (`docs/put` sudah ~0,3 detik/put begitu snapshot Automerge
/// membesar). Kelangkaan itu justru alasannya cacat ini bertahan lama tanpa terlihat.
fn frame_data(msg: Result<String, BroadcastStreamRecvError>, dropped: &AtomicU64) -> String {
    match msg {
        Ok(data) => data,
        // Pelanggan ini tak sanggup mengikuti bus (kapasitas 512) → `n` event HILANG permanen
        // dari stream-nya. Kalau di sini `Err(_) => None`, gap-nya senyap total, `n` bahkan
        // tak di-bind. Itu pola yang persis sama dengan `GossipEvt::Lagged` di `topic_reader`,
        // dan di sana ia sudah dianggap cacat.
        //
        // Yang dikirim ganti BUKAN event yang hilang — kernel tak menyimpannya — melainkan
        // KABAR bahwa ada yang hilang. Itu cukup, karena tiap jenis event yang penting punya
        // jalan pulang sendiri yang sudah ada: `presence`/`pin_status` punya snapshot,
        // `mailbox` punya inbox durable, `change`/`feed` punya store + resync. Yang selama
        // ini hilang cuma PENGETAHUAN bahwa jalan pulang itu perlu ditempuh.
        Err(BroadcastStreamRecvError::Lagged(n)) => {
            dropped.fetch_add(n, Ordering::Relaxed);
            warn!(dropped = n, "pelanggan /events tertinggal — event dibuang");
            json!({ "type": "lagged", "dropped": n }).to_string()
        }
    }
}

#[cfg(test)]
mod sse_tests {
    use super::*;
    use tokio::sync::broadcast;

    /// Bus melimpah → pelanggan HARUS diberi tahu, bukan dibiarkan mengira tak ada yang hilang.
    #[tokio::test]
    async fn pelanggan_tertinggal_dapat_frame_lagged_dan_ikut_terhitung() {
        let (tx, rx) = broadcast::channel::<String>(4);
        let mut stream = BroadcastStream::new(rx);
        for i in 0..10 {
            tx.send(format!("{{\"type\":\"change\",\"i\":{i}}}")).unwrap();
        }
        let dropped = AtomicU64::new(0);

        // Yang pertama sampai ke pelanggan adalah KABAR kehilangan, bukan diam-diam melompat.
        let pertama = frame_data(stream.next().await.expect("ada item"), &dropped);
        let v: serde_json::Value = serde_json::from_str(&pertama).expect("json");
        assert_eq!(v["type"], "lagged");
        assert_eq!(v["dropped"], 6, "10 dikirim, kapasitas 4 → 6 terbuang");
        assert_eq!(dropped.load(Ordering::Relaxed), 6, "counter ikut naik");

        // Dan stream-nya TETAP HIDUP — sisa event menyusul apa adanya.
        let kedua = frame_data(stream.next().await.expect("stream tak boleh mati"), &dropped);
        assert!(kedua.contains("\"type\":\"change\""));
        assert_eq!(dropped.load(Ordering::Relaxed), 6, "event normal tak menaikkan counter");
    }

    #[tokio::test]
    async fn jalur_normal_meneruskan_apa_adanya() {
        let (tx, rx) = broadcast::channel::<String>(8);
        let mut stream = BroadcastStream::new(rx);
        tx.send("{\"type\":\"presence\"}".to_string()).unwrap();
        let dropped = AtomicU64::new(0);
        let f = frame_data(stream.next().await.expect("ada item"), &dropped);
        assert_eq!(f, "{\"type\":\"presence\"}");
        assert_eq!(dropped.load(Ordering::Relaxed), 0);
    }
}

/// `GET /topics` — daftar subscription gossip yang HIDUP di proses ini + tetangganya.
///
/// Satu-satunya jendela ke `node.topics` dari luar. Tanpa ini "feed tak ter-subscribe
/// sesudah restart" mustahil dikonfirmasi tanpa menebak — persis yang membuat cacat
/// gossip-pasca-restart lolos berbulan-bulan (`/presence/online` cuma bilang "kosong",
/// tak bilang topic mana yang hilang).
///
/// PERINGATAN soal `neighbors`: angkanya PEMBUKUAN KITA (`node.online_peers`, diisi event
/// `NeighborUp`/`NeighborDown` yang sampai ke `topic_reader`), bukan pembacaan langsung
/// keanggotaan swarm. Satu `NeighborDown` yang tak pernah datang = angka ini bohong sampai
/// reader-nya mati — dan itu sudah pernah terjadi (`20260809-02`). Karena itu field-nya
/// dinamai `neighbors_presence` dan didampingi `source`; untuk keadaan yang tak lewat tangan
/// kita, baca `GET /gossip/stats`.
pub(crate) async fn topics_list(State(node): State<Node>) -> impl IntoResponse {
    let modes: Vec<(String, TopicMode)> = {
        let t = node.topics.lock().await;
        t.iter().map(|(k, (_, m, _))| (k.clone(), *m)).collect()
    };
    let online = node.online_peers.lock().await;
    let mut topics: Vec<_> = modes
        .into_iter()
        .map(|(topic, mode)| {
            let mut peers: Vec<String> = online
                .get(&topic)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            peers.sort();
            json!({
                "topic": topic,
                "mode": mode.label(),
                // `neighbors` dipertahankan demi pembaca/skrip lama; `neighbors_presence`
                // adalah nama yang jujur untuk angka yang sama.
                "neighbors": peers.len(),
                "neighbors_presence": peers.len(),
                "source": "presence-bookkeeping",
                "peers": peers,
            })
        })
        .collect();
    topics.sort_by(|a, b| a["topic"].as_str().cmp(&b["topic"].as_str()));
    Json(json!({ "topics": topics }))
}

#[derive(Deserialize)]
pub(crate) struct SubscribeReq {
    topic: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    members: Vec<String>,
}

/// `POST /topics/subscribe` — pubsub ephemeral generik (`mode` opsional, default ephemeral).
pub(crate) async fn topics_subscribe(
    State(node): State<Node>,
    Json(req): Json<SubscribeReq>,
) -> impl IntoResponse {
    let mode = match req.mode.as_str() {
        "" | "ephemeral" => TopicMode::Ephemeral,
        "merge_doc" => TopicMode::MergeDoc,
        "append_feed" => TopicMode::AppendFeed,
        other => return bad_request(&format!("mode tak dikenal: {other}")),
    };
    let bootstrap: Vec<EndpointId> = req.members.iter().filter_map(|m| m.parse().ok()).collect();
    match ensure_subscribed(&node, &req.topic, mode, bootstrap).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(e) => bad_request(&e.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct PublishReq {
    topic: String,
    /// base64 bytes opaque.
    payload: String,
}

/// `POST /topics/publish` — broadcast bytes opaque ke topic ephemeral yang di-subscribe.
pub(crate) async fn topics_publish(
    State(node): State<Node>,
    Json(req): Json<PublishReq>,
) -> impl IntoResponse {
    let Some(bytes) = b64_decode(&req.payload) else {
        return bad_request("payload bukan base64 valid");
    };
    // Ephemeral TIDAK punya catch-up ("pesan hilang ya hilang"), jadi di sini penjagaan
    // ukuran tak bisa dijawab dgn dorongan terarah seperti di doc/feed — satu-satunya
    // kontrak yang jujur adalah MENOLAK. Tanpa ini, payload kebesaran bukan cuma gagal
    // terkirim: ia mengembalikan `TooLarge` di `write_frame` dan mematikan koneksi ke
    // tetangga untuk SEMUA topic (lihat GOSSIP_WIRE_LIMIT).
    if bytes.len() >= GOSSIP_PAYLOAD_LIMIT {
        return bad_request(&format!(
            "payload {} byte melewati batas frame gossip {} byte — topic ephemeral tak punya \
             jalur cadangan, pakai doc/feed untuk muatan sebesar ini",
            bytes.len(),
            GOSSIP_PAYLOAD_LIMIT
        ));
    }
    // Aplikasi tak boleh memalsukan colekan: penerima memakainya untuk memutuskan MEN-DIAL
    // peer yang disebut di dalamnya, dan sentinel memang tak ditandatangani.
    if crate::sentinel::is_sentinel(&bytes) {
        return bad_request("payload memakai penanda internal kernel (sentinel) — tak diizinkan");
    }
    let sender = {
        let topics = node.topics.lock().await;
        match topics.get(&req.topic) {
            Some((s, TopicMode::Ephemeral, _)) => s.clone(),
            Some((_, m, _)) => return bad_request(&format!("topic ber-mode {m:?}, bukan ephemeral")),
            None => return bad_request("topic belum di-subscribe"),
        }
    };
    if let Err(e) = sender.broadcast(Bytes::from(bytes)).await {
        return bad_request(&format!("broadcast gagal: {e}"));
    }
    info!(topic = %req.topic, "topic publish ok");
    Json(json!({ "ok": true })).into_response()
}
