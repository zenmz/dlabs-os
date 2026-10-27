# Contacts & Directory — ContactStore, Discovery, Presence

> Index folder: [`README.md`](README.md).

## `ContactStore` — CRDT disync ke peer manapun

Skema **flat scalar** `contact:{endpoint_id}:{nickname, enc_pubkey, enc_pubkey_sig,
updated_at}` di `ROOT` — bukan nested map (nested map cuma aman kalau dokumen single-actor
tak pernah merge dengan dokumen asing). **Hanya empat atribut ini yang di-CRDT** (di-sync
ke peer manapun via `contact-sync`): semuanya atribut **transport generik & buta-domain**
(endpoint_id, kunci enkripsi, nama self-asserted, timestamp) — sah tinggal di kernel.
`local_name` & `trusted` **BUKAN** CRDT — itu preferensi/penilaian LOKAL sepihak node ini,
disimpan di store privat sendiri (lihat di bawah). Field lama `self_name`/`hint_name`/`kind`/
`role` sudah **tidak ada** (dihapus; positioning kernel diperjelas — atribut directory
generik saja).

- **`nickname` — nama SELF-ASSERTED**, dibroadcast **pemilik** endpoint_id itu sendiri. **Lahir
  di daemon** (`boot.rs::prepare_local`, satu titik dengan address ed25519): kalau
  `config.presence_name` (override user) kosong & `ContactStore` belum punya nickname-diri,
  daemon menyemai default acak 6-digit SEKALI — persisten di automerge, jadi **stabil lintas
  restart** (tak regenerate). Laravel TAK meng-generate — ia cuma **pembaca**. Ini satu-satunya nama yang menyebar via CRDT — sah sbg atribut directory.
- **`enc_pubkey` (X25519) TERIKAT tanda tangan pemiliknya** — `enc_pubkey_sig` =
  `identity.sign(enc_pubkey_hex)` (ed25519 transport). `ContactStore::enc_pubkey_of(id)`
  (`contacts.rs`) mengembalikan kunci **hanya bila** `verify_ed25519(id, sig, enc_pubkey)`
  lolos (fail-closed) — mengikat kunci enkripsi ke identitas endpoint_id. Ini yang **menutup
  MITM poisoning lewat full-merge CRDT**: peer jahat yang menimpa `enc_pubkey` peer lain
  lewat sync tak bisa memalsukan sig pemiliknya → kunci palsu ditolak, jalur mailbox/enkripsi
  doc tak bisa dibajak. `upsert_self_enc_pubkey` menulis pasangan (kunci, sig) diri sendiri.
- **Hapus kontak berlaku global, kecuali untuk entri diri** (ADR-217). `DELETE
  /crdt/contacts/{id}` menghapus keempat atribut `id`, dan merge CRDT menyebarkan
  penghapusan itu ke setiap peer yang ber-sync. Entri diri tak ikut hilang:
  `ContactStore` memegang (`enc_pubkey`, `enc_pubkey_sig`, nickname) diri sejak boot dan
  `ensure_own` menulis lagi sesudah `sync_receive` yang menerapkan perubahan (paling banyak
  sekali per sesi sync), saat `upsert` atas diri sendiri, dan di awal tiap tick maintenance.
  `enc_pubkey`/`enc_pubkey_sig` ditegakkan persis (nilai lain dicatat `warn!` lalu ditimpa);
  nickname dan `updated_at` hanya ditulis bila hilang, karena dua daemon beridentitas sama
  dengan nickname berbeda akan saling menimpa tanpa henti. Tulisan ulang itu lebih baru
  secara kausal daripada penghapusannya, jadi ia menang di merge dan kembali ke peer yang
  tadinya menghapus. `DELETE` atas endpoint diri sendiri ditolak daemon (`400 kontak diri tak
  bisa dihapus`) dan Laravel (`DELETE /api/p2p/contacts/{diri}` → 422
  `p2p.contact_self_removal`, tanpa memanggil daemon); `upsert` atas diri tak memicu sync
  ke diri sendiri. Tanpa ini, satu `removeContact` di node mana pun membuat node yang
  dihapus menolak event feed miliknya sendiri (`feed.rs` gerbang `is_known`) dan membuat peer
  kehilangan `enc_pubkey`-nya sampai p2pd node itu restart, sehingga mailbox E2E ke node itu
  mati senyap. Konsekuensinya: menghapus kontak X hanya bertahan sampai X sinkron lagi dengan
  node itu atau dengan peer mana pun yang sudah menerima tulisan ulangnya, termasuk bila X
  sedang offline saat dihapus.
- **`local_name` — override nama LOKAL & PRIVAT**, hidup di store lokal
  `daemons/p2p/src/local_names.rs` (file `local_names.json`, pola identik `pins.rs`/
  `trust.rs`) dan **tak pernah** di CRDT: field CRDT ikut ter-broadcast ke seluruh swarm
  lewat full-merge `ContactSyncProto` (label pribadi bocor + spoofable/saling-timpa LWW
  lintas node). Nilai ini tak pernah keluar dari node ini. `set_local_name` menulis ke sini
  (path HTTP tetap `PUT /crdt/contacts/{id}/local-name` demi kompat FE; string kosong =
  hapus override). `list_contacts` **menggabung** `local_name` dari store lokal ke tiap
  entri — persis pola `trusted` dari `trust.rs` (dua-duanya bukan CRDT).
- **`trusted`** — `bool`, `true` kalau ada bukti pertemuan fisik (mDNS-neighbor sama WiFi
  ATAU QR nonce terverifikasi). Juga **LOKAL, bukan CRDT** — `daemons/p2p/src/trust.rs`
  (`trusted_contacts.json`). **Existence vs trust dipisah sengaja** (lihat §3 planning doc
  di bawah): kontak hasil bootstrap direktori global/gosip CRDT/presence-search/manual paste
  SELALU `trusted=false` (exist-only). `upsert_contact` terima `trusted: bool` opsional
  (default `false`), tapi klaim `true` cuma diterima kalau endpoint_id terbukti mDNS-neighbor
  atau lewat `qr_nonce` valid — selain itu `400`.

## Liveness & ghost pruning (read-time)

**Masalah.** Direktori menumpuk *ghost*: `endpoint_id` peer yang sudah mati (volume di-wipe,
node di-reset) tetap tersimpan dan — justru karena anti-entropy yang bagus — menyebar merata
ke semua peer, lalu muncul di dialog "Obrolan baru" DChat.

**Fix pertama (0efbf10) GAGAL, dan alasannya penting.** Filter read-time-nya memakai
`updated_at > CONTACT_FRESH_MS` (30 hari). `updated_at` adalah waktu perubahan **KONTEN**
(nickname/enc_pubkey), **bukan** last-seen: ghost dari sesi minggu ini selalu "segar" dan
lolos filter. Karena itu klausa `updated_at` **tidak ada di predikat visibilitas** — juga
tidak sebagai OR, karena OR berarti mempertahankan bug-nya utuh.
`CONTACT_FRESH_MS` tetap dipakai `spawn_maintenance` untuk memilih target sync (peran yang
memang sah, lihat §Sync kontak swarm).

### Store lokal keempat: `liveness.json`

`daemons/p2p/src/liveness.rs` — **BUKAN CRDT**, pola identik `pins.rs`/`trust.rs`/
`local_names.rs`. Alasannya sejenis tapi lebih tajam: "aku terakhir berhasil menjangkau X
pada t" adalah pengamatan **sepihak** node ini. Kalau disebar lewat merge, (1) ghost bisa
**dibangkitkan** — satu peer dengan `last_ok` lama tinggal merge dan mayat hidup lagi di
seluruh mesh; (2) klaim "mati" jadi **spoofable** — peer jahat bisa menaikkan `fail_streak`
orang lain untuk menghilangkannya dari direktori tetangga. **Empat atribut CRDT tidak
bertambah.**

Per endpoint_id: `first_seen_ms` (kapan id ini pertama terlihat di direktori kita),
`last_ok_ms` (bukti hidup terakhir), `last_probe_ms` (kunci urut sweep, dipisah supaya tak
bias ke yang sehat), `fail_streak`.

### Predikat

```
is_stale = sudah_lewat_grace && !bukti_hidup_segar && fail_streak >= fail_streak_min
```

Kontak disembunyikan hanya kalau `is_stale` DAN bukan diri sendiri, bukan `trusted`, bukan
`pinned`, dan tidak sedang online. Entri yang belum pernah disemai → dianggap masih dalam
masa tenggang → **tampil**.

**Kenapa `fail_streak` (bukti mati POSITIF) dan bukan sekadar ketiadaan `last_ok`.** Kalau
syaratnya "tak ada bukti hidup", tiap kegagalan infrastruktur KITA sendiri (daemon baru
restart, sweep belum kebagian giliran, jaringan putus sebentar) akan menyembunyikan kontak
HIDUP secara massal — bug yang lebih buruk dari ghost. Aritmetikanya bisa dicek: sampel acak
`ANTIENTROPY_SAMPLE_SIZE`(=4)/tick memberi tiap kontak ~5760/N kesempatan per hari; pada
N=5000 itu ~1,15×/hari dan cakupan penuhnya ≈ `N·ln N / 4` tick ≈ **7,4 hari** — melewati TTL
24 jam. Dengan syarat `fail_streak`, kontak yang belum kebagian probe punya `fail_streak == 0`
→ tak pernah disembunyikan; sistem terdegradasi ke perilaku lama (tampilkan semua) saat
direktori terlalu besar untuk dibuktikan. Itu arah gagal yang benar.

### Sumber bukti

| Sumber | Lokasi |
|---|---|
| contact-sync outbound sukses | `tasks.rs` `sync_bounded` |
| **contact-sync inbound** (`conn.remote_id()`) | `contacts.rs` `ContactSyncProto::accept` |
| mailbox / signal / blob inbound (`remote_id`) | `mailbox.rs`, `signal.rs`, `blob.rs` |
| pong keepalive pin | `tasks.rs` `record_pin_link` |
| probe hantu 5-menitan yang sudah ada (**hanya sukses**, lihat bawah) | `tasks.rs` `reap_ghost_presence` |
| `NeighborUp` / byte gossip benar-benar sampai | `fabric.rs` `presence_up` |
| announce mDNS | `tasks.rs` `spawn_mdns_bridge` |
| probe liveness khusus (lihat bawah) | `tasks.rs` `probe_liveness` |

Hook **inbound** adalah yang menutup kasus peer yang HIDUP tapi tak pernah bisa kita dial
(NAT simetris / inbound-only): kanal QUIC iroh terautentikasi, jadi `remote_id()` adalah bukti
kriptografis. Tanpa itu, peer semacam ini akan terus menumpuk `fail_streak` lalu salah divonis.

**Sengaja BUKAN bukti:** `online_peer_ids()` sendirian (turunan `NeighborUp`/`Down`, terbukti
bohong dua arah — `reap_ghost_presence` ada justru karena itu; melaunderingnya jadi `last_ok`
akan menghidupkan mayat selamanya), `updated_at`, dan kehadiran di `/presence/list` (pool
presence justru **sumber** ghost lintas sesi di temuan aslinya).

### Probe pass di `spawn_maintenance`

Trigger sync (d): sapuan bukti-hidup, **probe ≠ sync**. Kandidat = kontak `\ (pinned ∪ online)`
— pin sudah dibuktikan keepalive tiap 20 detik, yang online sudah dibuktikan lalu-lintas
gossip. Urut `last_probe_ms` ASC (**round-robin deterministik, bukan sampel acak** — lihat
aritmetika di atas), `LIVENESS_PROBE_BATCH=8`/tick, konkurensi 4, timeout 8 detik, reuse
`ping_conn()`/`PING_ALPN`. Cakupan penuh = `N/8` tick.

**`fail_streak` sebenarnya mencatat kegagalan dial KITA, bukan kematian MEREKA** — dua
pengaman menutup celah itu:

1. **Guard "jaringan kita yang mati".** Kalau satu tick tak menghasilkan satu pun bukti hidup
   DAN tak ada peer online sama sekali, hasil tick itu **dibuang**, bukan dijadikan vonis.
   Tanpa ini, uplink putus berjam-jam sementara daemon tetap hidup akan melenyapkan seluruh
   direktori sekaligus — persis mode gagal yang doktrinnya bersumpah dihindari.
2. **`reap_ghost_presence` hanya menyumbang bukti HIDUP, tak pernah `mark_fail`.** Kandidatnya
   adalah peer yang menurut gossip sedang online; dial balik yang gagal ke situ justru kasus
   reachability asimetris yang reaper sendiri hormati dengan dua strike. Kalau kegagalan itu
   ikut menaikkan `fail_streak`, peer inbound-only akan selalu punya streak penuh — dan begitu
   reaper mencabutnya dari `online_peers`, escape hatch `online` hilang dan ia tersembunyi di
   detik yang sama.

Tick juga **keluar lebih awal kalau daftar kontak kosong**: `contacts` berasal dari
`list().unwrap_or_default()`, jadi satu error transien bisa membuat `retain_known(∅)` membuang
seluruh peta lalu mempersistkannya.

`seed_known`/`retain_known`/`flush` **hanya** di tick ini — **jangan** dari handler GET: kalau
seed tak dipersist, masa tenggang tak pernah kedaluwarsa dan seluruh fix jadi no-op senyap;
kalau dipersist, GET jadi menulis disk.

### Ambang: env var, JANGAN config.json

> **PERINGATAN.** `P2pService::writeDaemonConfig()` menulis ULANG `config.json` dengan tepat
> empat kunci (`relay_url`, `presence_url`, `presence_name`, `trusted_ca_pubkeys`). Field
> liveness apa pun yang ditambahkan ke `Settings` akan **terhapus diam-diam** tiap boot
> `p2p:listen`. Jangan pindahkan ambang ini ke sana.

| Env | Default | Nilai uji |
|---|---|---|
| `P2P_LIVENESS_TTL_MS` | 86400000 (24 jam) | 120000 |
| `P2P_LIVENESS_GRACE_MS` | 21600000 (6 jam) | 30000 |
| `P2P_LIVENESS_FAIL_STREAK` | 3 | 2 |
| `P2P_LIVENESS_HIDE` | 1 — kill switch, `0` = kumpulkan bukti tanpa menyembunyikan | 1 |

Nilai efektif di-log saat boot (`liveness policy aktif`) — tanpa itu, "fix tak jalan" tak bisa
dibedakan dari "binary lama masih jalan". `docker-compose.yml` sudah meneruskan keempatnya
(anchor `x-liveness-env`).

### Kontrak API

`GET /crdt/contacts` **dan** `GET /crdt/contacts/search` memakai predikat yang **sama** dan
menerima `include_stale=1` (jangan sembunyikan, cukup tandai `"stale": true`). Melewatkan
`search` = mengulang pola setengah-fix 0efbf10: DChat memakainya untuk "Cari di direktori
global", jadi ghost akan tetap muncul di sana.

Respons `list_contacts` bertambah `last_ok`, `first_seen`, `fail_streak`, `stale`. Ini fakta
**transport** ("peer menjawab QUIC pada t"), bukan semantik domain — sah diekspos kernel, dan
inilah yang membuat pruning bisa dibuktikan lewat `curl | jq` alih-alih menatap UI. Field
`stale` adalah **vonis**, bukan hasil filter: ia tetap dilaporkan walau `P2P_LIVENESS_HIDE=0`,
supaya kill switch tak ikut membutakan diagnosis.

> **Sisi Laravel: `P2pService::listContacts()` default `include_stale = true`.** Ini disengaja
> dan jangan dibalik. `GET /crdt/contacts` adalah satu-satunya API kontak yang dipunyai PHP,
> dan ia dipakai sebagai **predikat keputusan**, bukan cuma tampilan: `OrderMessenger::send()`
> menolak kirim kalau penerima "belum jadi kontak dikenal", `ResolvesFeedBootstrapMembers`
> merakit bootstrap feed dari sana, dan `SearchRanker`/`ReputationScorer` memakainya sebagai
> graf sosial. Kalau default-nya memfilter, penjual yang kebetulan lama offline mendadak "bukan
> kontak" → mailbox store-and-forward (yang justru dirancang untuk penerima offline) menolak
> bekerja, dan node berdirektori kecil bisa jadi pulau feed permanen. Satu-satunya pemanggil
> yang memfilter adalah `P2pController::contacts()` — lapisan tampilan.

### Aturan lock

`liveness` adalah **lock LEAF**: ambil paling akhir, jangan pegang lock lain selagi
memegangnya. `Visibility::build` (contacts.rs) menegakkannya secara struktural lewat pola
ambil→clone→drop. Konkretnya `mark_alive` dipanggil DI LUAR guard `contacts` (di `sync_bounded`,
bukan di dalam `sync_contacts_with_peer`) dan di luar guard `online_peers` (`presence_up`).
Ini `tokio::sync::Mutex` → salah urutan berarti hang senyap, bukan panic.

Sifatnya **non-destruktif**: data tetap di CRDT (tak ada tombstone — tombstone spoofable,
memicu ping-pong anti-entropy, dan permanen). Satu bukti hidup dari sumber mana pun langsung
memunculkan kontaknya kembali.

## Simplifikasi kontak pertama — LAN mDNS & presence cache publik

Alur tambah kontak dasar tetap manual (tukar `endpoint_id` 64-hex) — ini dua lapisan
**aditif** yang mengurangi gesekan di dua skenario tanpa mengubah kontrak
`ContactStore`/`ctx.p2p` yang sudah ada. LAN mDNS selalu jalan (tak ada matikan). Presence
cache aktif **otomatis by default** — `config/p2p.php` `presence_url` default menunjuk ke
Worker publik (`https://presence.dlabs.id`) begitu clone/install DLabsOS, tak ada toggle
enabled terpisah; kosongkan `presence_url` (via `Setting` override/UI) kalau mau mematikan
heartbeat instalasi tertentu.

> ⚠️ **Backend presence bisa diganti, dan di instalasi ini memang sudah.** `presence_url`
> efektif di-override ke **presence server self-hosted** (Node.js + Redis), bukan Cloudflare
> Worker — cek nilai nyatanya di `Setting p2p_config`/`.env`, jangan berasumsi dari default
> `config/p2p.php`. Konsekuensinya: seluruh rasionale kuota & TTL di bawah (1000 `put()`/hari
> free tier, TTL 90 menit) **hanya berlaku untuk backend Worker**. Interval heartbeat 1 jam
> (`HEARTBEAT_INTERVAL`, `tasks.rs`) tetap seperti apa adanya, tapi alasan aslinya sudah tak
> mengikat.

```mermaid
flowchart TB
    subgraph Skenario1 [Skenario 1: sesama LAN]
        direction LR
        DA1[Daemon A] <-->|mDNS broadcast/listen<br/>DiscoveryEvent| DA2[Daemon B]
        DA1 -->|GET /lan/neighbors| UIA[UI konsumen A]
    end
    subgraph Skenario2 [Skenario 2: lintas jaringan publik]
        direction LR
        DB1[Daemon A] -->|POST /heartbeat<br/>tiap 1 jam| WK["Cloudflare Worker<br/>presence.dlabs.id"]
        DB2[Daemon B] -->|GET /presence/search<br/>proxy| DB1B[Daemon B]
        DB1B -->|GET /presence?handle=| WK
        WK <--> KV[("Workers KV<br/>TTL 90 menit = rotate")]
    end
```

- **LAN neighbor discovery (mDNS) + jembatan ke `ContactStore`.** iroh 1.0 tak lagi bundle
  mDNS bawaan (dipindah ke crate resmi terpisah `iroh-mdns-address-lookup`). Registrasi
  (`setup_mdns`, `boot.rs`) pasang `MdnsAddressLookup` ke `endpoint.address_lookup()` (aditif —
  tak menggantikan pkarr/DNS/relay N0 untuk peer non-LAN); consumer stream `DiscoveryEvent::
  {Discovered,Expired}`-nya dispawn terpisah sbg **`spawn_mdns_bridge`** (`tasks.rs`, butuh
  `Node`). Endpoint `GET /lan/neighbors` expose tabel `lan_neighbors` in-memory (expire otomatis
  dari sisi crate, tanpa TTL manual). Daemon broadcast nama user (`Setting user_display_name`)
  sbg `UserData` mDNS supaya peer lain di LAN yang sama melihat nama, bukan cuma endpoint_id
  mentah. **Jembatan mDNS→ContactStore:** mengisi `lan_neighbors` saja buntu — dua peer se-LAN
  saling lihat di `/lan/neighbors` tapi `ContactStore`-nya tetap kosong satu sama lain. Karena
  itu tiap `Discovered` juga **memicu `sync_contacts_with_peer`** (CRDT merge,
  best-effort silent-fail) → kontak LAN masuk `ContactStore` OTOMATIS, **independen dari presence
  server maupun race boot config** (jalur discovery kedua, disjoint dari bootstrap presence).
  Anti-spam: dedup `MDNS_REDIAL_WINDOW` (5 mnt, `Discovered` bisa re-announce) + skip kalau sudah
  kontak fresh (`enc_pubkey` resolve) + concurrency `MDNS_SYNC_CONCURRENCY`. Kontak hasil jembatan
  ditandai **`trusted=true`** — bertemu via mDNS = bukti pertemuan fisik (LAN sama), salah satu
  bukti sah untuk trust (sejajar QR nonce, lihat gate `via_mdns` di `upsert_contact` + bagian
  `trusted` di atas). Trust LOKAL (`trust.rs`), bukan CRDT — tak ter-broadcast ke swarm.
- **Presence cache publik (Cloudflare Workers KV).** Untuk lintas-jaringan: daemon heartbeat
  `{endpoint_id, handle}` tiap **1 jam** (`HEARTBEAT_INTERVAL`, `daemons/p2p/src/tasks.rs`) ke
  Worker kecil (`daemons/p2p/presence-worker/`, deploy manual via `wrangler deploy` — lihat
  README di situ) yang menyimpan entri dengan `expirationTtl` **90 menit** (`TTL_SECONDS`,
  `presence-worker/src/index.js`; buffer 1.5x interval heartbeat, biar jitter jaringan tak
  bikin entri expired sebelum heartbeat berikutnya nyampe) — **cache yang rotate, bukan
  direktori permanen**: begitu daemon berhenti heartbeat, entri hilang sendiri. Interval
  **sengaja tidak 60 detik lagi** — Workers KV free tier cuma 1000 `put()`/hari, tiap
  heartbeat = 2 put (endpoint_id + index handle); 60 detik = ~2880 put/hari SATU daemon
  saja, sudah lewat kuota sendirian (kejadian nyata: heartbeat gagal total sepanjang hari
  dengan error `KV put() limit exceeded for the day`, cuma kelihatan lewat `wrangler tail`
  karena daemon diam-diam `let _ = ...` buang hasil POST). 1 jam = 48 put/hari/daemon, jauh
  di bawah kuota. **Ubah salah satu (interval daemon / TTL Worker) wajib ubah dua-duanya
  bareng**, kalau tidak entri bisa expired sebelum sempat di-refresh. Siapa saja boleh
  heartbeat (tak ada kontrol akses, keputusan desain eksplisit); satu-satunya guard adalah
  key KV utama = `endpoint_id` sendiri. Endpoint `GET /presence/search?handle=` di daemon
  jadi proxy ke Worker (browser tetap cuma bicara ke daemon lokal).
- **`GET /presence/list`** (Worker, baru) — daftar semua entri presence aktif (bukan cari
  satu handle), pakai Workers KV `list()` API, filter buang key index `handle:*` (regex
  endpoint_id hex 64 char), cap 200 hasil. **Bukan** direktori kontak — murni jembatan
  "siapa saja yang lagi online" buat bootstrap direktori (lihat bagian bootstrap di bawah).
  Belum ada proxy daemon utk endpoint ini (dipanggil langsung dari task Rust
  `spawn_directory_bootstrap`, bukan lewat HTTP publik daemon).
- **Trust model tak berubah.** Baik nama mDNS maupun handle presence cache
  **self-asserted**, sama seperti identitas kontak umumnya — identitas sesungguhnya tetap
  diverifikasi lewat handshake kriptografis iroh saat connect. Dua fitur ini cuma bantu
  *menemukan* kandidat `endpoint_id`, bukan sumber kebenaran identitas baru.
- **Config baru** (pola sama `relay_url`): `presence_url` — SATU field ini saja yang
  settable (`P2pService::presenceUrl()/setPresence($url)`, `GET/PUT /api/p2p/config`),
  default `https://presence.dlabs.id` (`config/p2p.php`). Tak ada field `presence_enabled`
  terpisah — presence aktif selama `presence_url` tidak kosong. URL berlaku tanpa restart
  daemon (config di-reload tiap tick heartbeat). `presence_name` di `config.json` =
  **override user saja** (`Setting p2p_nickname`, kosong kalau tak ada override) — bukan sumber
  nickname default. Handle yang dipakai heartbeat = `config.presence_name` (override) **ATAU
  fallback nickname-diri di `ContactStore`** yang sudah disemai daemon di boot. Jadi presence
  **tidak menunggu Laravel** menulis `presence_name`. Nama mDNS tetap butuh restart daemon utk
  ambil nilai terbaru (dipatri saat bind endpoint).
- **config.json di-seed di boot oleh `p2p:listen`, bukan lazy dari FE.**
  `P2pListen::handle()` (proses residen, start barengan p2pd di Docker
  supervisord + host drunnerd) memanggil `writeDaemonConfig()` **sekali di awal** → `relay_url`/
  `presence_url`/`trusted_ca` sampai ke daemon di fresh boot tanpa perlu buka UI. Ini titik
  provision non-UI paling andal (file-write murni, daemon serap via heartbeat short-retry).
- **Presence tak tergantung config.json lagi (nickname self-seed).** Karena nickname-diri lahir
  di daemon (`prepare_local`, sebelum serve) & heartbeat fallback ke `ContactStore`, iterasi
  pertama `spawn_presence_heartbeat` sudah punya handle — node fresh langsung terdaftar, tak ada
  first-tick-race. `PRESENCE_RETRY_INTERVAL` (**5 detik**) tetap dipakai untuk kasus
  `presence_url` kosong (presence dimatikan) — poll murah baca `Settings::load()` sampai diisi.
  **Aman dari spam:** short-retry HANYA saat belum ada attempt POST sama sekali; POST yang
  gagal (presence server down) TIDAK memicu short-retry — tetap tidur penuh, jadi node tak
  pernah jadi vektor hammer ke server yang down.

```mermaid
sequenceDiagram
    participant A as Daemon A (heartbeat)
    participant W as Cloudflare Worker
    participant KV as Workers KV
    participant B as Daemon B (cari)
    participant UI as UI konsumen (B)

    loop tiap 1 jam, hanya kalau presence_url terisi (default: sudah terisi)
        A->>W: POST /heartbeat {endpoint_id, handle}
        W->>KV: put(endpoint_id, ..., ttl=90menit)
        W->>KV: put("handle:"+handle, endpoint_id, ttl=90menit)
    end

    Note over KV: Entri auto-expire kalau A berhenti heartbeat — rotate, bukan direktori permanen.

    UI->>B: cari handle "A"
    B->>W: GET /presence/search?handle=A (proxy)
    W->>KV: get("handle:A") → endpoint_id
    W->>KV: get(endpoint_id) → {endpoint_id,handle,last_seen}
    W-->>B: {endpoint_id,handle,last_seen} / 404 kalau expired
    B-->>UI: tampilkan hasil → tombol "Tambah" → addContact()
```

## Sync kontak swarm — `ContactStore` disebar transitif antar peer

Begitu daemon connect ke **satu** peer manapun, keduanya tukar seluruh `ContactStore` —
kontak baru hasil merge itu otomatis jadi kandidat sync tick berikutnya, sehingga jaringan
meluas **transitif** tanpa perlu tahu semua endpoint_id di muka. Mirip discovery swarm
BitTorrent (kenal satu node → dapat peer-list-nya → meluas).

```mermaid
flowchart LR
    A[Daemon A<br/>kenal: B, C]
    B[Daemon B<br/>kenal: A]
    C((Daemon C<br/>belum online))

    B -->|dial contact-sync /1<br/>sync incremental digest-first (delta)| A
    A -.->|balas snapshot A<br/>berisi kontak B DAN C| B
    Note1["B sekarang tahu C —\nTANPA pernah add manual.\nTick berikutnya B akan coba dial C juga."]
    B -.-> Note1
```

**Trigger sync**: (1) **segera setelah `POST /crdt/contacts` (`upsert_contact`)** — spawn
`sync_contacts_with_peer` best-effort ke kontak yang baru ditambah, jadi `enc_pubkey`/`nickname`
peer ke-fetch dalam hitungan detik (tanpa ini kontak baru tak bisa langsung dikirimi pesan
terenkripsi — ECDH mailbox butuh `enc_pubkey`); (2) task periodic `spawn_maintenance`
(`tasks.rs`) tiap 60 detik — **BUKAN dial semua kontak tiap tick**. Tiap kontak simpan
`updated_at` (di-refresh lewat sync langsung MAUPUN merge CRDT tidak langsung dari peer lain).
Tick dial kontak yang: (a) `updated_at`-nya **sudah lewat `CONTACT_FRESH_MS` (30 hari)**, ATAU
(b) **`enc_pubkey`-nya masih `null` (belum resolve)** — jaring pengaman kalau sync awal (1)
gagal karena peer offline saat di-add: tiap tick dicoba ulang sampai identitas peer terisi,
bukan menunggu 30 hari. Keduanya dibatasi `MAINTENANCE_EXPIRED_BATCH`; (c) **EPIDEMIC
ANTI-ENTROPY** — **sampel ACAK kecil (`ANTIENTROPY_SAMPLE_SIZE=4`) dari SEMUA kontak known**
(terlepas fresh/expired) tiap tick. Ini yang bikin **PERUBAHAN konvergen** (mis. nickname
override) ke seluruh mesh dalam O(log N) ronde — tanpa (c), (a)+(b) cuma refresh expired/unresolved
sehingga perubahan pada kontak fresh **tak pernah merambat** ke peer yang tak terhubung (nyangkut
s/d 30 hari). Fan-out per node tetap KECIL (anti-spam §2b terjaga), dan murah karena sync kini
**digest-first** (lihat bawah). Alasan batasan (a)+(b): dial-semua-tiap-tick jadi vektor beban/spam
begitu direktori membesar — lihat
[`45-p2p-global-directory-sync.md`](../../../10-planning/45-p2p-global-directory-sync.md)
§2b. Peer offline/gagal = diam, dicoba lagi tick berikutnya. **(d) probe liveness** — sapuan
bukti-hidup terpisah di tick yang sama; **probe ≠ sync** (dial `PING_ALPN`, tak menukar CRDT)
dan urutannya **deterministik**, bukan acak seperti (c). Lihat §Liveness & ghost pruning.

**Wire sync = protokol INCREMENTAL Automerge (digest-first), bukan full-snapshot.** `contact-sync`
(ALPN `.../contact-sync/1`) memakai `AutoCommit::sync()` (`doc.rs` `sync_generate`/`sync_receive`,
`contacts.rs` loop multi-ronde length-prefixed): kedua sisi tukar heads/bloom kecil dulu, lalu HANYA
**delta** yang masing-masing kurang. Kalau sudah sama → beberapa byte lalu selesai. **Inilah yang
mendamaikan anti-spam vs CRDT**: sync boleh SERING (jadi konvergen) karena MURAH + fan-out terbatas.
Initiator kirim-dulu, responder baca-dulu (anti-deadlock); responder
punya timeout per-read (anti slow-loris); cap `SYNC_MAX_ROUNDS`. Korektnes merge & anti-MITM tak
berubah (verifikasi enc_pubkey tetap di READ). ALPN `/1` — wire tak kompatibel dengan `/0`.

**Nickname default lahir di daemon, bukan menunggu FE.** Karena default disemai
saat boot (`prepare_local`) & tersimpan di `ContactStore`, node **selalu** punya `nickname` diri
sejak detik pertama — peer yang sync duluan langsung dapat nama, bukan `null`/fallback endpoint_id.
Tak ada ketergantungan pada "app harus pernah dibuka dulu".

**Ganti nickname (override) langsung nyebar + event `contacts`/`identity` (WS-D).** Ganti nama
lewat DChat Settings: `setPresenceNickname()` tulis `Setting p2p_nickname` → `writeDaemonConfig()`
(config.json `presence_name` = override) → `POST /config/nickname/refresh` (`diagnostics.rs`)
me-re-baca `presence_name` dari config, tulis `nickname` diri ke `ContactStore` SEKARANG, lalu
`push_self_nickname` (`tasks.rs`) push contact-sync SEGERA ke peer terhubung (**online ∪ pinned ∪
mDNS `lan_neighbors`**, bukan seluruh direktori — jaga prinsip §2b) → nyebar dalam hitungan detik.
Handler itu juga `emit` event `{type:"identity"}` ke SSE `/events` supaya cermin Laravel
(`p2p_effective_nickname`, di-mirror `p2p:listen`) ikut sinkron. **`lan_neighbors` disertakan**
menutup celah nyata: dua peer se-LAN yang saling kenal lewat jembatan mDNS BELUM tentu
gossip-connected (contact-sync itu dial sekali, bukan langganan topic) → tanpa ini, nickname baru
tak pernah nyampai ke neighbor (push miss → maintenance skip kontak fresh → nyangkut `null` s/d
expired). Bersama jembatan mDNS (yang saat sync awal menarik nickname kalau peer sudah punya),
keduanya menutup dua urutan: siapa pun yang generate/discover duluan.

**Cermin nickname ke Laravel via SSE (bukan poll HTTP).** Laravel jadi pembaca: daemon push frame
`{type:"identity", endpoint_id, nickname}` di SSE `/events` (`fabric.rs::events_sse`,
**snapshot-on-connect** — diprepend tiap subscriber baru/reconnect), proses residen `p2p:listen`
menyalin ke `Setting p2p_effective_nickname`. `P2pService::presenceNickname()` baca urutan:
override `p2p_nickname` → cermin `p2p_effective_nickname` → cold-start `GET /identity` (on-demand,
best-effort). `GET /identity` daemon kini mengembalikan `nickname` juga.

> **Limitasi sadar — tak ada "reset ke default".** Nickname selalu punya nilai (default self-seed
> ATAU override). Mengganti override = kirim nilai baru non-kosong; **mengosongkan** override tak
> didukung: `P2pController::updateConfig` menjaga `if (! empty($nickname))` → submit kosong
> diabaikan (bukan reset). Kalau kelak mau fitur "kembalikan ke acak", `refresh_nickname` pada
> `presence_name` kosong harus di-set meng-generate ulang + emit `identity` (sekarang early-return).
Setiap merge contact-sync yang mengubah directory (baik `sync_contacts_with_peer` sisi kita
maupun `ContactSyncProto::accept` sisi peer) meng-emit event SSE `contacts` (buta domain,
sekadar sinyal "directory berubah") supaya sidebar FE refresh reaktif tanpa polling.

**ALPN contact-sync** — beda penting dari sync CRDT topic-gated: **TIDAK topic-gated**,
terbuka ke peer manapun yang dial. Konsisten dengan keputusan desain presence cache ("semua
boleh heartbeat") — trust masih terbuka di fase ini. Lapisan keamanan lanjutan: mekanisme
**CA (Certificate Authority) + keypair pub/priv** (lihat [`10-transport-api.md`](10-transport-api.md),
sudah diimplementasikan).

## Bootstrap direktori awal — sampling paralel ke kandidat presence (baru)

Menjawab masalah "node baru pertama kali online, `ContactStore` kosong → tick
maintenance di atas tak ada apa pun buat di-dial". `spawn_directory_bootstrap`
(`daemons/p2p/src/tasks.rs`), dipanggil sejajar `spawn_presence_heartbeat`/
`spawn_maintenance` di `boot.rs::run()`, jalan **SEKALI** per proses (bukan loop
selamanya):

1. Cek `ContactStore` — kalau sudah ada kontak peer (selain diri sendiri), langsung
   `return` (skip). Ini juga yang bikin "sekali doang" tanpa perlu file marker
   terpisah: hapus manual `contacts.automerge` → node "terlihat baru" lagi →
   bootstrap otomatis jalan ulang di boot berikutnya (perilaku yang diinginkan).
2. **Tunggu `presence_url` terisi — EVENT-DRIVEN (toleransi race boot).** Di fresh container
   `config.json` baru ditulis Laravel belasan **s/d ratusan** detik SETELAH `p2pd` boot
   (`Settings::default()` sementara, `presence_url = None`; race non-deterministik, bergantung
   beban boot Laravel/Octane/migrate — di uji nyata 18s vs 112/131s), jadi menyerah di percobaan
   pertama berarti node yang boot-nya berat **tak pernah** bootstrap seumur proses (gejala:
   "kontak tak muncul di fresh install"). Budget waktu tetap juga rapuh — budget berapa pun
   adalah taruhan. Bootstrap **menunggu event `Node.config_ready`** (`tokio::
   sync::Notify`, di-notify oleh handler `POST /config/nickname/refresh` yang dipanggil Laravel
   PERSIS setelah `writeDaemonConfig()`) **ATAU** poll pendek `PRESENCE_RETRY_INTERVAL` (5 detik,
   jaring *lost-wakeup* — `notify_waiters()` cuma bangunkan waiter yang sedang parkir) — **TANPA
   batas waktu**, jadi seberapa lama pun config telat tetap kekejar (mirip loop heartbeat yang
   sudah terbukti). Di tengah tunggu, kalau `ContactStore` keburu terisi lewat jalur lain
   (jembatan mDNS/manual), bootstrap **self-cancel** (`return`) — presence jadi moot. Trade-off:
   kalau presence genuinely tak dikonfigurasi (`presence_url` kosong permanen) + `ContactStore`
   kosong, loop poll 5s jalan terus (murni `Settings::load()` disk-read, nol network) — konsisten
   pola heartbeat, bukan mekanisme asing.
3. `GET {presence_url}/presence/list` — daftar kandidat online (endpoint baru Worker,
   lihat di atas). Kandidat KV **tidak pernah** ditulis langsung ke `ContactStore` —
   cuma dipakai sebagai target *connect beneran*.
4. Sampai 10 kandidat diproses **paralel** (`tokio::task::JoinSet`), tiap kandidat
   dial via `sync_contacts_with_peer` (protokol `ContactSyncProto` yang sama, CRDT
   merge dua arah asli) dibungkus `tokio::time::timeout` 15 detik. Data kontak yang
   masuk `ContactStore` murni hasil merge CRDT ini — bukan dump mentah dari KV
   (KV cuma tahu `endpoint_id`+`handle`, tak punya `enc_pubkey` dst; itu baru ada
   setelah sync P2P beneran).
5. Kandidat yang jauh lebih lambat dari yang lain (>3x median durasi kandidat yang
   sudah selesai, dievaluasi tiap 1 detik) DAN masih ada sisa kandidat di pool →
   di-`abort()` beneran (bukan nunggu timeout), diganti kandidat baru. Kalau
   kandidat online <10, jalan semua apa adanya tanpa swap.
6. Berhenti kalau pool kandidat habis atau wall-clock budget 2 menit tercapai.

Efek samping penting: karena sync dua arah, begitu node baru dial kandidat, **node
baru juga otomatis masuk `ContactStore` kandidat itu** — inilah mekanisme
"mendaftarkan diri ke direktori global" (bukan lewat heartbeat, yang murni sinyal
online). Kontak hasil bootstrap = *exist-only* (`trusted` kosong) — lihat pemisahan
existence/trust di atas.

### Discovery direktori periodik — jaring kandidat presence BARU

`spawn_directory_bootstrap` cuma jalan **sekali** saat `ContactStore` kosong. Itu
menyingkap lubang: begitu node **sudah kenal seseorang lewat jalur MANA PUN** (mDNS
LAN, add manual, gosip CRDT, atau bootstrap itu sendiri), `already_known` jadi `true`
dan bootstrap `return` permanen — node **tak pernah lagi** menyentuh presence untuk
menemukan kontak baru. Akibat nyata (terkonfirmasi via `curl GET /crdt/contacts` tiap
daemon): dua cluster yang berbagi `presence_url` yang **sama** tapi tak pernah saling
dial tak akan pernah bertemu — mis. dua peer LAN yang keburu saling kenal lewat mDNS
(lebih cepat dari bootstrap presence) tak pernah menemukan 4 peer lain di pool presence
yang identik, walau semuanya online di direktori yang sama.

`spawn_directory_discovery` (`daemons/p2p/src/tasks.rs`, dipanggil sejajar
`spawn_directory_bootstrap` di `boot.rs::run()`) menutup lubang itu — **loop periodik**,
tiap `DIRECTORY_DISCOVERY_INTERVAL` (**6 jam**, sengaja jauh lebih jarang dari tick
maintenance 60s & heartbeat 1 jam; menemukan kontak yang benar-benar baru itu kebutuhan
yang jarang berubah). Tiap tick:

1. **Skip kalau `ContactStore` kosong** — itu ranah `spawn_directory_bootstrap`; discovery
   ini fokus kasus "sudah ada kontak tapi mungkin ada kandidat presence baru yang belum
   dikenal" (hindari duplikasi kerja bootstrap).
2. `GET {presence_url}/presence/list`, lalu filter kandidat yang **BELUM ada di
   `ContactStore`** (dan bukan diri sendiri). Ini **beda tegas** dari `spawn_maintenance`
   yang me-refresh kontak **yang SUDAH dikenal** tapi expired/`enc_pubkey` null — discovery
   tak menyentuh kontak yang sudah dikenal sama sekali; tanggung jawab keduanya tak
   tumpang tindih.
3. Dial paling banyak **`DISCOVERY_NEW_BATCH` (5)** kandidat baru saja via `sync_bounded`
   (CRDT merge dua arah yang sama seperti bootstrap/maintenance) — **bukan** dial-semua-
   kandidat-baru sekaligus. Sekali kenal satu peer dari cluster lain, seluruh direktori
   cluster itu ikut menyebar **transitif** lewat contact-sync (tick maintenance), jadi
   batch kecil sudah cukup; sisanya (kalau pool presence membesar) terjaring di tick
   discovery berikutnya. Ini yang menjaga prinsip **"jangan dial semua kandidat tiap
   tick"** ([`45-p2p-global-directory-sync.md`](../../../10-planning/45-p2p-global-directory-sync.md)
   §2b) — lewat interval longgar + batch kecil, bukan cuma soal kuota presence (self-host
   mungkin tak berkuota ketat seperti CF Workers KV free tier).

Semua konstanta (`DIRECTORY_DISCOVERY_INTERVAL`, `DISCOVERY_NEW_BATCH`) bernama +
dikomentari alasannya di `tasks.rs`, mengikuti pola konstanta lain di file itu. Buta
domain: presence tetap cuma jembatan menemukan `endpoint_id`, data kontak murni hasil
sync CRDT — sama seperti bootstrap.
