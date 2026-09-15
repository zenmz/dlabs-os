# Transport & Referensi API

> Index folder: [`README.md`](README.md). Untuk konsep/topologi/rasionale desain, baca
> [`00-konsep-topologi.md`](00-konsep-topologi.md) — dokumen ini murni kontrak: route apa
> yang ada, modul mana yang memilikinya, dan di mana kode baru seharusnya ditaruh.

Dokumen ini adalah referensi **permukaan API + struktur modul** daemon `p2pd`
(`daemons/p2p/`).

## Kontrak stabilitas

Semua route di bawah **hanya** boleh dipanggil lewat `ctx.p2p`
(`resources/js/kernel/p2p/client.js`) atau `App\Services\P2pService` (Laravel) —
plugin tidak pernah memanggil HTTP daemon langsung. Perubahan route atau field wajib
mengupdate kedua konsumen itu di commit yang sama.

## Lima pipa (semua payload opaque)

Kernel hanya tahu **bentuk pipa transport**, bukan **arti payload**. Tak ada satu pun
semantik domain (chat/marketplace/wallet) di Rust — semua jadi profil plugin di atas
lima pipa generik ini. `TopicMode {Ephemeral, MergeDoc, AppendFeed}` = mode rekonsiliasi
murni, dipilih pemanggil saat subscribe; kernel tak pernah tahu topic itu "chat" atau
"dmarket".

Empat pipa pertama memindahkan **pesan**; yang kelima memindahkan **byte** — sambungan
apa adanya, dua arah, dan kernel tak menafsir satu pun di antaranya.

| Pipa | Semantik | Modul | Route utama | SSE event | Detail |
|---|---|---|---|---|---|
| **mailbox** | 1:1 terenkripsi (ECDH X25519 + ChaCha20 + sig ed25519), at-least-once, dedupe `(app,id)`, store-and-forward, **pendaratan durable di penerima**; frame membawa `sender` yang sudah terverifikasi tanda tangan | `mailbox.rs` | `POST /mailbox/send`, `GET /mailbox/status`, `GET /mailbox/inbox`, `POST /mailbox/ack` | `mailbox`, `delivered` | [`40-mailbox.md`](40-mailbox.md) |
| **topic** (pubsub) | broadcast ephemeral opaque | `fabric.rs` | `POST /topics/subscribe`, `/topics/publish` | `topic` | — |
| **doc** | shared state CRDT-LWW opaque (Automerge, wire = bytes snapshot; value bisa terenkripsi per-topic) | `doc.rs`, `merge_sync.rs` | `POST /docs`, `/docs/put`, `/docs/put_many`, `/docs/delete`, `/docs/forget`, `/docs/key`, `GET /docs/entries` | `change` | [`30-doc-fabric.md`](30-doc-fabric.md) |
| **feed** | shared state append-only content-addressed fork-aware opaque | `feed.rs` | `POST /feed/subscribe`, `/feed/append`, `GET /feed/inventory`, `/feed/get`, `/feed/heads`, `/feed/status` | `feed`, `feed_fork`, `feed_full` | [`50-feed.md`](50-feed.md) |
| **stream** | terowongan byte dua arah berpagar (loopback ↔ loopback lintas mesin), tanpa retry & tanpa penafsiran | `stream.rs` | `GET /streams` | — | §Pipa stream di bawah |

## Route substrat (generik, buta domain)

| Route | Method | Modul Rust | Metode `ctx.p2p` | Catatan |
|---|---|---|---|---|
| `/healthz` | GET | `boot.rs` | – | health check |
| `/identity` | GET | `diagnostics.rs` | `identity()` | |
| `/config` | GET/POST | `diagnostics.rs` | `config.get/set` | `restart_required` di respons POST |
| `/config/nickname/refresh` | POST | `diagnostics.rs` | – | re-baca nickname dari config + push segera ke peer terhubung (WS-D), lihat [`20-contacts-directory.md`](20-contacts-directory.md) |
| `/connect` | POST | `diagnostics.rs` | – | diagnostik direct/relay |
| `/crdt/contacts`, `/crdt/contacts/{id}`, `/crdt/contacts/{id}/local-name` | GET/POST/DELETE/PUT | `contacts.rs` | `contacts.*` | proxy via `P2pService`, lihat [`20-contacts-directory.md`](20-contacts-directory.md) |
| `/crdt/contacts/search` | GET | `contacts.rs` | `contacts.search()` | Cari di direktori global; **memakai predikat visibilitas yang sama** dgn `/crdt/contacts` (`?include_stale=1` untuk memunculkan yang tersembunyi) |
| `/trust/qr/issue` | POST | `trust.rs` | – | Terbitkan nonce QR (challenge-response); dipakai `POST /api/p2p/trust/qr-nonce` di sisi Laravel |
| `/pins`, `/pins/status`, `/pins/{id}` | GET/PUT | `pins.rs` | – | auto-connect keep-alive (preferensi lokal, bukan CRDT), lihat [`60-trust-resilience.md`](60-trust-resilience.md) |
| `/ca/status`, `/ca/issue`, `/ca/import-cert`, `/ca/trust`, `/ca/trust/{pubkey}` | GET/POST/DELETE | `ca.rs` | – | |
| `/blobs`, `/blobs/{id}` | POST/GET | `blob.rs` | `sendFile/fileUrl` | gate kontak dikenal. POST **simpan byte lokal dulu, baru dial** → peer tak terjangkau/tanpa ack bukan error: balas `200 {ok:false, queued:true, id}` supaya pemanggil tetap bisa mencatat metadata & penerima menarik byte-nya lewat `/blobs/pull`. `502` hanya untuk kegagalan sejati (dulu peer offline = 502 tanpa id, pesannya hilang tanpa jejak). Dial dibatasi `BLOB_DIAL_TIMEOUT` 15 detik → `reason: "connect: timed out (15s)"` |
| `/blobs/pull` | POST | `blob.rs` | `pullFile` | tarik byte `id` dari `peer` (store-and-forward "lite": pengirim simpan salinan → penerima yg offline saat kirim tarik byte begitu pengirim online). Verifikasi sha256==id. Gate kontak dikenal (ALPN `BLOB_PULL`). Dial dibatasi `BLOB_DIAL_TIMEOUT` 15 detik (pembacaan sesudahnya `PULL_READ_TIMEOUT` 30 detik) → peer mati = `502 {"error":"connect: timed out (15s)"}` dalam ~15 detik, bukan menggantung menit-menit; FE membacanya sbg `unreachable` → status blob `missing` |
| `/custody/status` | GET | `custody.rs` | – | `{count, bytes, cap}` gudang titipan byte. Diagnostik satu-satunya untuk jalur custody (tanpa ini uji e2e cuma bisa `docker exec ls`) |
| `/streams` | GET | `stream.rs` | – | Terowongan: entri `expose`/`forward` yang BERLAKU + byte & koneksi tiap entri, entri config yang **ditolak saat muat** beserta alasannya, dan 16 penolakan koneksi terakhir. Config-nya `streams.json` di runtime dir — **bukan** `config.json`, yang ditulis ulang Laravel dengan daftar kunci tetap (field terowongan di sana akan lenyap tanpa jejak pada penulisan berikutnya) |
| `/blobs/status` | GET | `blob.rs` | – | `{count, bytes, cap, local_bytes, local_cap, pinned, ttl_secs}` direktori `incoming/`. Sejajar `/custody/status`; kegagalan pengukuran → **503**, bukan `(0,0)` |
| `/blobs/pins`, `/blobs/{id}/pin` | GET/PUT | `blob.rs` | `blobPins/blobPin` | Sematkan byte supaya housekeeping tak menyapunya. **Domain-netral** — tak ada `reason`/`app`/`order_id`; kernel cuma tahu "id ini tak boleh disapu". Melepas pin **tidak** menghapus byte, ia cuma kembali jadi kandidat sapu |
| `/signal` | POST | `signal.rs` | `signal()` | WebRTC SDP/ICE relay, opaque |
| `/lan/neighbors`, `/presence/search`, `/presence/online` | GET | `diagnostics.rs` | `lan.neighbors/presence.search` | `/presence/online` = keanggotaan **swarm gossip** (union `NeighborUp/Down` **plus** peer yang byte-nya benar-benar sampai, lihat catatan di bawah tabel), **bukan** konektivitas iroh — mailbox bisa lancar sementara ini kosong. Lihat [`20-contacts-directory.md`](20-contacts-directory.md) |
| `/topics` | GET | `fabric.rs` | – | Diagnostik: daftar subscription gossip yang **hidup di proses ini** + tetangganya (`{topic, mode, neighbors, neighbors_presence, source, peers}`). Registry `node.topics` in-memory, jadi inilah satu-satunya cara memastikan langganan feed/doc benar-benar terpasang (mis. sesudah daemon restart). **Angka tetangganya PEMBUKUAN KITA** (`source: presence-bookkeeping`), bukan bacaan swarm — untuk keadaan yang tak lewat tangan kita pakai `/gossip/stats` |
| `/gossip/stats` | GET | `diagnostics.rs` | – | Metrik **actor iroh-gossip** apa adanya: `neighbor_up/down`, `msgs_data_sent/recv`, `actor_tick_dialer_*`. Sumber kedua yang independen dari `presence_up/down` kita — dipakai memisahkan "tak pernah punya tetangga" vs "punya tetangga tapi data tak mengalir" vs "data masuk tapi reader kita diam". Global se-proses (bukan per-topic) → baca sebagai **delta** antara dua pembacaan. |
| `/events` (SSE) | GET | `boot.rs`, `fabric.rs` | `on()` | satu stream, semua tipe event (per-pipa di tabel atas; substrat: `signal`, `presence`, `identity` [snapshot-on-connect], `contacts` [directory berubah, WS-D], `pin_status` [transisi keep-alive pin, WS-C], `file`/`file-progress` [transfer blob]). ⚠️ **`presence_snapshot` tidak pernah dipancarkan** — listener untuknya di `client.js` adalah kode mati; snapshot awal presence ditarik lewat `GET /presence/online`. `delivered` kini di-emit dial-langsung MAUPUN retry/proxy sukses (lihat [`40-mailbox.md`](40-mailbox.md)). **`lagged`** (2026-08-16) = pelanggan INI tertinggal dan `dropped` event dibuang dari stream-nya; bukan event yang hilang melainkan KABAR bahwa ada yang hilang, sebab tiap jenis event penting punya jalan pulang sendiri (snapshot `presence`/`pin_status`, inbox durable `mailbox`, store+resync `change`/`feed`) — yang selama ini hilang cuma pengetahuan bahwa jalan pulang itu perlu ditempuh. Dulu `Err(_) => None`: senyap total, tanpa log, tanpa counter. Angkanya kumulatif di `GET /gossip/stats` → `events_dropped` (satu-satunya kolom di sana yang bukan milik iroh-gossip). Konsumen: `p2p:listen` menguras inbox, `client.js` menarik ulang snapshot presence+pin |

ALPN: `GOSSIP`, `PING`, `BLOB`, `BLOB_PULL`, `CUSTODY_STORE`, `CUSTODY_DELIVER`, `SIGNAL`,
`CONTACT_SYNC`, `MAILBOX`(+relay), `MERGE_SYNC`(doc), `FEED_SYNC`, `STREAM`.

**Custody — byte tetap sampai walau pengirim tak pernah online lagi** (`custody.rs`, 2026-08-15).
`/blobs/pull` di atas membuat PENGIRIM satu-satunya sumber byte; laptop yang tak menyala lagi =
file tak pernah datang. Custody menutup itu dengan menitipkan salinan ke ≤3 kontak, analogi
`mailbox::store_via_swarm` untuk muatan besar (mailbox berhenti di 400KB, blob boleh 64MB).

- **Terenkripsi untuk penitip — termasuk metadatanya.** Byte di `custody/` selalu ciphertext
  ECDH X25519 pengirim↔penerima (ChaCha20-Poly1305 per chunk 256KB, framing
  `[u32 len][nonce][ct]`), dan **nama file + mime disegel** di field `sealed` dengan kunci yang
  sama. Yang tersisa polos di header hanyalah yang dibutuhkan gudang untuk memutuskan: siapa
  untuk siapa, sebesar apa, sampai kapan. (Sempat tidak begitu: nama file polos di header
  membuat "penitip tak bisa membaca" hanya benar untuk isi, sementara
  `hasil-usg-anak-pertama.jpg` bocor utuh ke tiga kontak.)
- **Anti-replay**: `issued_at` ikut ditandatangani, ditolak kalau lebih tua dari TTL **maupun
  lebih dari 5 menit di masa depan** (pengirim menandatangani headernya sendiri — tanpa batas
  atas, bundel ber-`issued_at` tahun 2100 lolos selamanya). Tanpa ini penangkalnya cuma
  "file-nya sudah ada", yang lenyap begitu pemilik menghapus filenya.
- Yang **tetap terlihat** penitip: siapa-untuk-siapa, ukuran persis, `blob_id` (sidik jari isi),
  dan waktu titip. Isi dan nama tidak. Jangan menyebut jalur ini anonim — ia rahasia, bukan
  tanpa jejak sosial.
- Byte tanda tangan memakai **panjang-prefix**, bukan pemisah `0`: dua field biner
  bersebelahan yang dipisah `0` bisa dibelah ulang di posisi lain menjadi byte tanda tangan
  yang identik, dan penitip bisa memakai itu untuk *melucuti* segel metadata (bukan
  membacanya) tanpa merusak tanda tangan.
- **Jangkar integritas = sha256 PLAINTEXT hasil dekripsi == `blob_id`.** Tiap frame AEAD-nya sah
  sendiri, jadi chunk yang di-reorder/dibuang penitip HANYA tertangkap di sini. Jangan pernah
  melewatkan pemeriksaan itu.
- **Arah push**: penitip yang mengantar (tick 90 detik, ≤2 antaran per tick, backoff
  per-penerima 60 detik→×2→6 jam; penerima terjangkau tetap kena backoff tapi dibatasi 5 menit,
  supaya peer online yang selalu menolak tak memonopoli jatah tick selamanya). Sengaja task
  sendiri, bukan menumpang `spawn_maintenance` — satu antaran 64MB bisa lebih lama dari satu tick
  maintenance dan akan menyandera contact-sync + sweep. **Housekeeping pun task ketiga yang
  terpisah lagi** (`custody_sweep`): dengan plafon transfer yang longgar, satu tick antaran bisa
  sah-sah saja memakan berjam-jam di link lambat, dan sweep/evict tak boleh ikut menunggu — kalau
  ikut, `.part` yatim menumpuk padahal ia dihitung ke kuota.
- **Offer 3-jawaban sebelum byte mengalir**: `1` kirim · `0` sudah punya (penitip HAPUS titipan,
  ini sukses) · `2` sedang sibuk/kuota (coba lagi). Tanpa jawaban ketiga, tiga penitip yang
  menawarkan bersamaan sama-sama mengalirkan 64MB yang sama.
- **Gate SENGAJA asimetris**: ALPN titip mewajibkan `remote_id == header.sender` + kontak dikenal;
  ALPN antar TIDAK menggerbangi si pengetuk (penitip boleh asing) melainkan tanda tangan ed25519
  **pengirim asli** + `is_known(sender)` di sisi penerima. Menyeragamkannya mematikan fitur.
- **Kuota pre-flight + reservasi** (sebelum byte melintas): 64MB/file, 2GB total
  (`P2P_CUSTODY_MAX_BYTES`), 256MB per pengirim, 10 titipan per pasangan, TTL 7 hari, LRU buang
  tertua, dan plafon terpisah 512MB untuk entri lokal (yang kebal LRU). Angka ter-commit saja
  **tidak cukup** — N koneksi paralel sama-sama membaca total lama dan semuanya lolos, jadi byte
  yang dijanjikan direservasi lebih dulu (RAII) sebelum kita menjawab "kirim".
- **Batas frame gossip 4096 byte, dan melanggarnya memutus koneksi — bukan menjatuhkan pesan.**
  `Gossip::builder()` di `boot.rs` sengaja TIDAK memanggil `max_message_size`, jadi berlaku
  `DEFAULT_MAX_MESSAGE_SIZE` milik iroh-gossip. Menaikkannya = perubahan protokol de facto
  (`read_lp` menolak berdasar batas milik PENERIMA), jadi peer versi lama akan putus. Karena
  wire doc = **snapshot penuh** dan `MAX_FEED_PAYLOAD` 400 KB jauh di atas batas itu,
  pelanggaran adalah keadaan normal, bukan kasus pinggiran: tiap event katalog DMarket terukur
  ~5550 byte. Karena itu `doc.rs`/`feed.rs` **melewati broadcast** untuk muatan ≥
  `GOSSIP_PAYLOAD_LIMIT` (`fabric.rs`) dan menggantinya dengan **dua jalur sekaligus**:
  (1) **colekan sentinel** ~190 byte yang muat di frame, jadi plumtree
  menyebarkannya ke seluruh swarm dan tiap penerima menarik muatannya sendiri lewat
  merge-sync/feed-sync — lihat [`80-sentinel.md`](80-sentinel.md); (2) **dorongan terarah**
  lewat ALPN ke `online_peers ∪ topic_members` (cap 8) yang tetap dipertahankan sebagai sabuk
  pengaman untuk peer yang belum jadi tetangga plumtree. `/topics/publish` (ephemeral, tak
  punya jalur cadangan) **menolak** di muka. Dua jebakan yang menyertainya: `GossipSender::broadcast()` selalu
  membalas `Ok` (ia cuma mengantre perintah) sehingga cabang `Err` di atasnya tak pernah bisa
  menyala, dan `send.finish()` di jalur push ALPN bukan berarti "diterima" — tanpa menunggu ack,
  `Connection` yang di-drop menutup koneksi sebelum lawan membaca.
- **Tak ada operasi kabel tanpa batas waktu**: idle-timeout 30 detik per baca/tulis + plafon
  total per transfer. Ini bukan kosmetik — `push_to_custodians` berjalan INLINE di tick, jadi
  satu kontak yang menjawab lalu diam akan membekukan seluruh subsistem custody (antaran,
  sweep, evict) sampai daemon restart, senyap tanpa log.
- **Nol perubahan sisi browser/PHP**: saat byte mendarat, penerima menulis `incoming/{id}` +
  `{id}.mime` lalu memancarkan SSE `file` yang bentuknya identik jalur langsung (`from` =
  **pengirim asli**, plus penanda `via:"custody"`), sehingga `blobs.js::markReady` dan
  `MailboxMessageFoldListener` bekerja tanpa tahu jalur ini ada.
- Pengirim menyimpan entri custody-nya sendiri (`local:true`) dan mencoba replikasi ulang tiap
  tick sampai ≥1 penitip menerima — mailbox tak punya ini, dan tanpanya fitur gagal persis pada
  skenario "semua kontak kebetulan offline saat file dikirim".
- **Pola "mendarat durable dulu, SSE cuma pemberitahuan" berlaku untuk mailbox juga**
  (`mailbox_inbox/`) — tanpa itu, pesan yang mendarat saat tak ada pelanggan `/events` hilang
  bagi lapisan aplikasi sementara dedupe menolak kiriman ulangnya. Dikuras `p2p:listen` lewat
  `GET /mailbox/inbox` + `POST /mailbox/ack`. Lihat [`40-mailbox.md`](40-mailbox.md).
- **Bus `/events` tidak menelan gap-nya sendiri.** Pelanggan yang tertinggal menerima frame
  `lagged` berisi jumlah yang dibuang, dan tiap konsumen menempuh jalan pulangnya
  masing-masing (kuras inbox, tarik ulang snapshot presence/pin). Inilah yang membuat
  pendaratan durable di atas benar-benar terpakai — tanpa kabar itu, tak ada satu pihak pun
  yang tahu bahwa perlu menguras.

**Direktori blob `incoming/` — kuota, TTL, dan tiga kekebalan** (`blob_store.rs`, 2026-08-15).
Sebelum ini ia tumbuh SELAMANYA: nol TTL, nol kuota, nol GC — satu-satunya penghapusan yang
pernah menyentuhnya cuma sapuan `*.tmp`. Yang membuatnya tak bisa diselesaikan dengan "pasang
TTL" adalah kenyataan bahwa hampir semua isinya masih dirujuk: tiap `file.id` di doc CRDT DChat
(seumur riwayat), `artifactHash` rilis yang diiklankan sbg mirror, `proof_blob_id` order, dan
sumber entri custody lokal.

- **Kernel tak bisa memindai doc untuk menemukan referensi itu.** Value doc DChat terenkripsi dan
  `topic_keys` tak dipersist, jadi sesudah restart kernel melihat NOL referensi. Mark-and-sweep
  atas doc CRDT karena itu **mustahil**, bukan cuma mahal — jangan mencoba merancangnya lagi.
- Penggantinya **tiga kekebalan**: (1) **asal-lokal** — byte yang kita unggah sendiri
  (`POST /blobs`) tak pernah kena LRU/TTL, karena kita satu-satunya sumber pull bagi penerima
  yang belum menarik; (2) **pin** dari lapisan aplikasi (`PUT /blobs/{id}/pin`); (3) **masa
  tenggang** 24 jam, menutup jendela antara byte mendarat dan doc CRDT/DB merujuknya.
- **Pembukuan = sidecar JSON per blob** (`{id}.meta`: `origin`, `received_at`, `last_access`,
  `size`, `adopted_at`), bukan index tunggal — direktori ini punya **lima penulis**, salah
  satunya proses lain (`ArtifactStore::materializeToBlobStore()` di PHP). Bukan mtime/atime
  juga: atime praktis mati, `link()` di sisi PHP membuat mtime blob = mtime zip sumbernya, dan
  timestamp tak bisa menyimpan asal sama sekali.
- **Blob warisan diadopsi, bukan ditebak**: yang tanpa `.meta` distempel `origin:"unknown"` +
  `adopted_at`, diperlakukan remote TAPI kebal selama 14 hari. Jebakan yang harus tetap dijaga:
  `custody::file_age_ms` memulangkan `now - 0` kalau mtime tak terbaca → umur 56 tahun → TTL
  menghapus seketika. `blob_store::mtime_ms` **sengaja berbeda** — gagal baca ⇒ `now`.
- **`last_access` nol I/O di jalur render**: `GET /blobs/{id}` dipanggil tiap kali browser
  menggambar satu foto, jadi sentuhannya ditampung peta memori (`blob_atime`, plafon 4096) dan
  dilipat ke sidecar sekali per tick.
- Plafon: **8 GiB** total (`P2P_BLOB_MAX_BYTES`) dengan **2 GiB** terpisah untuk asal-lokal —
  rasio yang sama dgn custody, dan bukan hiasan: tanpa plafon terpisah untuk yang kebal-LRU,
  sweeper *churn* (membuang blob orang tiap tick karena total tak pernah bisa turun). TTL
  **180 hari** (`P2P_BLOB_TTL_SECS`, `0` = mati) — kelasnya beda dari mailbox/custody 7 hari:
  di sana byte sedang *transit*, di sini byte sedang *dimiliki*. Tick 300 detik
  (`P2P_BLOB_TICK_SECS`); `P2P_BLOB_GRACE_MS`/`P2P_BLOB_ADOPT_GRACE_MS` ada **demi e2e**.
- **Siapa memasang pin di PHP**: `ReleasePublishService` (sesudah materialize),
  `ArtifactFetcher` (byte baru tiba & lolos verifikasi), `MirrorDirectory::advertise` (mengiklankan
  = berjanji melayani; janji tanpa kekebalan = peer menarik ke 404). Yang tak punya titik tulis —
  bukti bayar sisi penjual, dan seluruh blob **warisan** — ditutup `php artisan p2p:blob-pins:sync`,
  yang dipanggil sekali di boot dari `p2p:listen` (**bukan** cron; keputusan "tak ada cron" untuk
  desktop single-user tetap berlaku). `--prune` default MATI: menyisakan pin cuma menahan byte,
  mencabut pin yang salah menghilangkan byte permanen.
- Yang **boleh** hilang: lampiran kiriman orang yang lama tak dibuka. DChat sudah memperlakukan
  itu sebagai keadaan normal (`lib/blobs.js`: status `missing` + tarik ulang ke author).
- Terbukti hidup di VPS kemenpora-dev (`dchat-transport-e2e.sh --only=kuota`, kuota uji 6 MiB): B
  turun dari `count=6 bytes=12583596` ke `count=2 bytes=4194532` sementara blob TERPIN (yang
  paling tua kedua) selamat dan yang tertua tak-terpin memang 404; A memegang 12 MB asal-lokal
  — dua kali lipat kuota — dan tak kehilangan satu pun. Merah dulu dgn binary lama, dan yang
  menangkapnya **kontrol negatif**: lima asersi lain lolos hijau untuk fitur yang belum ada.

**Dari mana presence tahu siapa yang hidup.** `NeighborUp`/`NeighborDown` dari iroh-gossip
tak bisa dipercaya sendirian:

- Node yang baru restart bisa MENERIMA gossip tanpa pernah melihat `NeighborUp` (keanggotaan
  dipegang sisi lawan) → presence-nya nol sementara data mengalir. Karena itu setiap `Received`
  ikut menandai `delivered_from` sebagai hidup — byte yang sampai adalah bukti yang lebih
  keras daripada event keanggotaan.
- `NeighborDown` **tidak dijamin datang**: peer yang prosesnya mati terukur meninggalkan
  `neighbor_down: 0` di sisi yang hidup. Karena itu tick `spawn_gossip_health` (5 menit)
  menjalankan `reap_ghost_presence()` — satu probe `PING_ALPN` per peer, yang bisu dicabut lewat
  `presence_down` yang sama (SSE `offline` tetap terkirim).

Konsekuensinya untuk debugging: `/presence/online` dan `/topics` sekarang mendekati kenyataan,
tapi keduanya tetap turunan. Kalau sedang membuktikan cacat gossip, mulai dari `/gossip/stats`.

## Pipa stream — terowongan byte berpagar

Ada karena satu kebutuhan yang tak bisa dilayani empat pipa lain: **panel yang mengawasi
daemon di mesin lain**. Yang dibutuhkannya HTTP biasa plus SSE/WS per detik, sementara
`topic` menolak muatan di atas batas frame gossip, `mailbox` satu arah at-least-once tanpa
stream, dan `doc`/`feed` adalah state bersama — bukan sambungan.

Bentuknya sesederhana namanya: p2pd sisi A membuka **listener TCP loopback**, tiap koneksi
yang masuk jadi satu stream ALPN ke peer B, dan p2pd B menyambungkannya ke **alamat
loopback** di mesinnya. Yang menyeberang byte apa adanya; tak ada penafsiran, tak ada
retry, tak ada antrean. Konsumen yang butuh sambung-ulang melakukannya sendiri — SSE/WS
memang sudah begitu.

```
panel (mesin A)                                     daemon (mesin B)
127.0.0.1:13033 ──► p2pd A ══ STREAM_ALPN ══► p2pd B ──► 127.0.0.1:3033
     listener            (terenkripsi, NAT-traversal iroh)      addr
```

Config-nya `streams.json` di runtime dir masing-masing, dimuat **saat boot**:

```json
// sisi tujuan
{"expose": [{"nama": "panel", "addr": "127.0.0.1:3033", "peers": ["<pubkey>"], "max_koneksi": 32}]}
// sisi yang menjangkau
{"forward": [{"nama": "panel", "peer": "<pubkey tujuan>", "listen": "127.0.0.1:13033"}]}
```

### Pagarnya, dan apa yang TIDAK dijaminnya

Terowongan tanpa pagar mengubah tiap peer jadi jalan masuk ke seluruh LAN mesin tujuan.
Yang menahannya ada di **sisi tujuan** dan semuanya fail-closed:

| Pagar | Bentuknya |
|---|---|
| Hanya loopback | `addr` & `listen` non-loopback **ditolak saat muat**, bukan diterima lalu diharapkan tak dipakai |
| Hanya nama terdaftar | nama yang tak ada di `expose` ditolak; tak ada jatuh-ke-entri-pertama |
| Hanya peer yang disebut | `peers` kosong = **nol peer**, bukan semua |
| Plafon koneksi | per entri, bawaan 32; dinaikkan dulu baru diperiksa supaya N stream serentak tak sama-sama lolos |

Yang **tidak** dijamin, dan jangan dibaca sebaliknya: gerbang kontak yang menyertai daftar
`peers` bukan lapisan kedua yang berdiri sendiri — jembatan mDNS menjadikan tetangga LAN
kontak dikenal dengan sendirinya, jadi di jaringan yang sama ia nyaris selalu terpenuhi.
Gunanya sempit: mencabut kontak ikut mencabut terowongan. Yang menahan beban adalah daftar
`peers`.

### Dua biner memakai pipa ini, dan pagarnya tidak sama

Pipa `stream` tinggal di crate sendiri (`daemons/p2p/terowongan/`) karena runner jauh
DMigrasi menaruh data plane di mesin yang tak boleh membawa kernel — lihat
[`19-runner-jauh.md`](../../../../plugins/DMigrasi/docs/19-runner-jauh.md). Yang memuatnya:

| Biner | `lapisan` di `GET /streams` | Punya direktori kontak? |
|---|---|---|
| `p2pd` | `["peers","kontak"]` | ya |
| `terowongand` (`daemons/p2p/terowongand/`) | `["peers"]` | tidak |

Bedanya **dilaporkan**, bukan didiamkan: dua build yang memakai kode terowongan yang sama
dengan pagar yang berbeda akan menghasilkan `/streams` yang terbaca identik, dan sesudah
itu "pagar yang hilang" tak bisa dibedakan dari "pagar yang lolos". Yang menahan beban di
keduanya tetap daftar `peers` — dan di `terowongand` itu terbukti sendirian, karena di
sana gerbang kontak memang tak ada sama sekali.

Menambah metode ke trait `Inang` berarti menambah satu hal lagi yang harus dipunyai mesin
jauh; itu batas yang disengaja, bukan kekurangan yang menunggu dilengkapi.

Entri config yang tak lolos pemeriksaan **ditolak dan dilaporkan** di `GET /streams`
bersama alasannya — config yang setengah berlaku terbaca persis seperti config yang
berlaku penuh, dan itu keadaan yang tak boleh dibiarkan senyap. Begitu pula bedanya
"berkas tak ada" (normal, pemasangan satu mesin) dan "berkas ada tapi tak terurai".

Bukti: `daemons/p2p/fixture/stream-proof.sh` — tiga p2pd polos di satu mesin, delapan
bagian, tiap penolakan berpasangan dengan keberhasilan lewat daemon yang sama. Terbukti
bisa MERAH (gerbang dilonggarkan → bagian 4, 6, dan 7 gagal). Batasnya dinyatakan di
kepala skrip: NAT/relay/hole-punch tak tersentuh, dan gerbang kontak tak diuji di sana.

Pasangannya `daemons/p2p/fixture/terowongan-proof.sh` — asersi yang sama di atas
`terowongand`, plus bagian yang menuntut `lapisan` kedua biner BERBEDA. Satu baris yang
dilonggarkan di crate `terowongan` memerahkan **kedua** skrip; kalau cuma satu yang
memerah, kedua biner tak benar-benar memakai kode yang sama.

## Peta modul Rust (`daemons/p2p/src/`)

| File | Tanggung jawab |
|---|---|
| `main.rs` | Daftar modul, entrypoint |
| `boot.rs` | Bootstrap dua fase `prepare_local()`/`join_network()` + router HTTP + ALPN |
| `cli.rs`, `settings.rs`, `util.rs` | Argumen CLI, config, helper |
| `state.rs` | `Node`, `TopicMode`, state bersama |
| `crypto.rs` | ECDH X25519, ChaCha20-Poly1305 |
| `fabric.rs` | `TopicMode`, `ensure_subscribed`, `topic_reader` by-mode, SSE fan-in |
| `merge_sync.rs` | Catch-up sync CRDT generik (`doc`) |
| `contacts.rs` | `ContactStore` (CRDT: nickname/enc_pubkey/sig), contact-sync swarm |
| `local_names.rs`, `pins.rs`, `trust.rs`, `liveness.rs` | Empat store LOKAL per-node (BUKAN CRDT): override nama / auto-connect pin / trusted / bukti hidup — file JSON masing-masing. `trust.rs` **juga** memegang `TRUST_QR_ALPN` + alur nonce challenge-response, bukan sekadar file preferensi |
| `doc.rs` | `DocStore` CRDT-LWW opaque |
| `feed.rs` | Append-only content-addressed fork-aware — lihat [`50-feed.md`](50-feed.md) |
| `mailbox.rs` | Mailbox point-to-point opaque, standar wajib channel baru — lihat [`40-mailbox.md`](40-mailbox.md) |
| `ca.rs` | CA komunitas, trust keypair |
| `blob.rs`, `signal.rs` | Transfer file, signaling WebRTC |
| `stream.rs` | **Adapter saja** sejak pipa `stream` pindah ke crate `terowongan/`: `impl Inang for Node` (gerbang kontak + liveness) dan pembungkus axum `GET /streams`. Logikanya di `daemons/p2p/terowongan/src/lib.rs`, dipakai bersama biner `terowongand/` |
| `blob_store.rs` | Pembukuan + housekeeping direktori `incoming/`: sidecar `{id}.meta`, pin (`blob_pins.json`), kuota/TTL/LRU dgn tiga kekebalan. **Satu-satunya pemilik penghapusan di direktori itu** — sapuan `*.tmp` pindah ke sini dari `custody.rs` |
| `diagnostics.rs` | `/identity`,`/config`,`/connect`,`/lan`,`/presence` |
| `tasks.rs` | Heartbeat + maintenance periodic |

Kalau ragu kode baru masuk kategori mana: kalau ia mengetahui **arti** payload (nama app,
format domain) → **jangan taruh di Rust sama sekali** — pakai `mailbox()`/`doc()`/`feed()`
dari plugin (lihat [`README.md`](README.md) §Batas kernel vs plugin).

## Fase bootstrap

Daemon memisahkan siapan data lokal (identity, config, CRDT store, metadata self) dari
network join (bind endpoint iroh, mDNS, protocol handler) lewat dua fungsi eksplisit
`prepare_local()`/`join_network()` di `boot.rs` — jaminan struktural (lewat tipe, bukan
sekadar urutan kode) bahwa semua prasyarat lokal siap sebelum daemon terjangkau di jaringan.

## SDK (dikonsumsi plugin — nol pekerjaan Rust untuk konsumen baru)

- JS `resources/js/kernel/p2p/client.js`: `ctx.p2p.{doc,mailbox,topic,feed,contacts,config,
  blob,signal,presence,lan}`. Payload di `topic`/`feed` base64; `doc`/`mailbox` string.
- PHP `App\Services\P2pService`: pengirim tipis `feedAppend/feedInventory/feedGet/feedHeads/
  mailboxSend/docPut/docEntries` + contacts/CA. Terima event feed via jembatan SSE
  `php artisan p2p:listen` → job → SQLite plugin; catch-up on-demand via inventory/get.
