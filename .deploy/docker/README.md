# Docker multi-peer — banyak instance DLabsOS untuk uji & deploy P2P/DChat

Harness ini menjalankan **beberapa instance DLabsOS lengkap** di satu atau banyak
mesin — tiap instance punya identity, DB, dan port sendiri. Dipakai untuk menguji
fitur yang menuntut lebih dari satu instalasi (P2P, DChat, DMarket lintas-node),
untuk menelusuri alur install → wizard "Welcome" → lock screen, dan untuk deploy
nyata ke homelab/VPS.

Beda tujuan dari `daemons/p2p/Dockerfile`, yang menguji NAT antara dua mesin di
jaringan berbeda dengan `--network host`.

## Struktur

Tiga image dalam satu garis keturunan, dan hanya yang terakhir diulang saat kode
berubah:

- **`Dockerfile.base`** → `dlabsos-base:local`. Lapisan OS: FrankenPHP + ekstensi PHP
  + supervisor. Tanpa source repo, supaya layer-nya tak ikut basi saat kode berubah.
- **`Dockerfile.builder`** → `dlabsos-builder:local`, `FROM` base + Go, Rust, Python,
  composer. PHP-nya bukan pelengkap: daemon dibangun lewat `php artisan daemon:build`,
  jadi penafsir manifest dan compiler harus satu tempat. Menurunkannya dari base juga
  yang menjamin glibc stage compile sama dengan stage jalan.
- **`Dockerfile` (akar)** → `dlabsos:latest`. Tiga stage: `deps` di atas builder,
  `assets` di `node:24` yang mengambil paket dari `deps`, `runtime` kembali ke base.
- **`supervisord.conf`** — proses dalam container: `octane`, `queue`, `p2plisten`,
  `p2pd`, `metricsd`, `caddy` (semua nyala); `aichatd` nonaktif default.
- **`entrypoint.sh`** — setup Laravel (key:generate, migrate, dst) + siapkan dir
  daemon, lalu start supervisord.
- **`.env.docker`** — template `.env` container.
- **`docker-compose.yml`** (akar) — 4 peer siap pakai (`peer-a`..`peer-d`).

## Cara pakai

```bash
# 1) Base lalu builder (sekali, atau tiap ganti versi PHP/Go/Rust). Urutannya wajib:
#    builder turun dari base.
make toolchain

# 2) Image DLabsOS — ULANGI HANYA INI tiap ganti kode
docker compose build

# 3) Jalankan
docker compose up
```

`.deploy/build-docker.sh` membungkus ketiganya (`--toolchain`) dan bisa sekalian
mendorong hasilnya ke registry (`--push`).

Image yang **terbit** ke registry tidak dibangun lewat langkah di atas: itu kerja CI
(`.gitea/workflows/build-image.yml`, runner `vps-amd64`, ADR-020). Langkah di atas
untuk membangun harness di mesin sendiri.

### Dependency tinggal di cache, bukan di image

`RUN --mount=type=cache` menyimpan registry cargo, module cache Go, cache pip/npm,
dan cache composer di luar layer image, dan isinya bertahan antar-build di mesin
yang sama. Build pertama di sebuah mesin mengunduh semuanya; sesudah itu tidak lagi,
kecuali lockfile berubah.

Cache itu **lokal** ke mesin yang membangun. Yang membuat itu tak jadi soal adalah
registry: mesin lain menarik image jadinya, bukan membangun ulang. Registry melayani
`linux/amd64` (dibangun native di homelab, ditarik VPS); Mac membangun arm64 untuk
dirinya sendiri, karena mengompilasi Rust lewat emulasi jauh lebih mahal daripada
membangun native di dua tempat.

### Paket mana yang ikut

Tidak ditentukan Dockerfile, dan bukan daftar nama. `php artisan package:prune-noncore`
membuang tiap `plugins/*`/`widgets/*` yang manifest-nya tanpa `"protected": true` —
penanda yang sama yang melarang paket bawaan dicopot (`App\Support\ProtectedPackage`).
Yang dibuang dicetak ke log build, jadi pohon sumber yang kotor terbaca, bukan
tersembunyi.

Letaknya di hulu dan itu disengaja: sebelum `composer dump-autoload`, sebelum
`daemon:build`, dan sebelum stage `assets` mengambil `plugins/`+`widgets/` dari
stage `deps`. Kebocoran terbesar justru di stage terakhir itu — `pluginLoader.js`
memakai `import.meta.glob('plugins/*/frontend/main.js')`, jadi paket apa pun yang
hadir saat `npm run build` ikut terbundel ke `public/build`.

### Daemon mana yang ikut

Tidak ditentukan Dockerfile. `php artisan daemon:build` membaca blok `"daemon"` di
tiap manifest — sumber yang sama yang dibaca `drunnerd` di produksi — lalu menaruh
artefaknya di `storage/daemons/{slug}`. Paket ber-daemon yang ada di repo ikut
terbangun; yang tak ada, tidak. Menambah paket baru tak menuntut berkas ini disentuh.

Konsekuensi yang diterima: build memakai `cargo build --release` sesuai manifest —
profil produksi, dengan LTO. Build pertama lama; berikutnya memakai cache mount yang
sudah hangat, dan binernya identik dengan yang dijalankan produksi.

## Kenapa `P2P_ALLOW_ORIGIN`/`P2P_DAEMON_BASE_PUBLIC` wajib diisi per-peer

Browser JS (`resources/js/kernel/p2p/client.js`) fetch **langsung** ke daemon p2pd
(SSE `/events`, dsb) — **bukan** lewat proxy Laravel. Tapi Laravel SENDIRI juga
manggil p2pd (proxy kontak, `P2pService`) — dua pemanggil, dua sudut pandang
jaringan berbeda, makanya `config/p2p.php` punya DUA base URL:
- `daemon_base` (env `P2P_DAEMON_BASE`, **TIDAK di-override** di compose) — dipakai
  Laravel sendiri (`Http::` di dalam container), tetap default
  `http://127.0.0.1:3040` (port container-internal, itu yang Laravel lihat).
- `daemon_base_public` (env `P2P_DAEMON_BASE_PUBLIC`, WAJIB di-override per peer) —
  dikirim ke BROWSER lewat `/api/p2p/info`, harus port **host-mapped**
  (`http://127.0.0.1:13040`, sesuai `-p 13040:3040`) — port 3040 polos tak
  terjangkau dari browser di host.
  (Bug ini sempat kejadian pas sesi tes pertama: sebelum dipisah, Laravel ikut
  dikasih port host `13040` dan gagal `cURL error 7: Failed to connect` karena
  port itu cuma valid dari luar container — makanya dipisah jadi dua config,
  lihat `app/Services/P2pService.php::daemonBase()` vs `publicDaemonBase()`.)
- `P2P_ALLOW_ORIGIN` (flag CORS p2pd) harus mencantumkan origin Laravel yang
  browser pakai (`http://localhost:15758`), karena request `Origin` header dari
  fetch itu ya alamat itu — default p2pd cuma cocok utk `:5758`.
- p2pd **wajib** bind `--addr 0.0.0.0:3040` (bukan `127.0.0.1`) di dalam container
  — publish port Docker (`-p`) hanya menjangkau proses yang listen di semua
  interface container, bukan cuma loopback container itu sendiri. Sudah begitu di
  `supervisord.conf`.

## Daemon yang dijalankan supervisord

Yang **dibangun** ditentukan manifest (lihat "Daemon mana yang ikut" di atas). Yang
**dinyalakan** ditentukan `supervisord.conf`, dan itu pilihan sadar — bukan semua
yang terbangun perlu hidup di harness ini.

- **`metricsd`**: alamat daemon untuk browser datang dari
  `METRICS_DAEMON_BASE_PUBLIC` lewat `/api/metrics/info` (`config/metrics.php`,
  `widgets/Metrics/frontend/metricsStore.js`), jadi tiap peer menunjuk port
  host-mapped-nya sendiri. Port `3030` wajib di-publish per-peer di compose — sudah
  begitu di `docker-compose.yml`.
- **`aichatd`**: butuh `CLAUDE_CODE_OAUTH_TOKEN`, yang dibaca dari
  `widgets/AiChat/daemon/ai-chat/.env` (`config.py`) atau dari env proses. Isi env
  di compose lalu `docker exec <container> supervisorctl start aichatd`.

## Gotcha uji ganti kode daemon — rebuild image saja TAK cukup

Named volume `peer-*-storage` me-mount `storage/daemons/p2p` (tempat **binary runtime `p2pd`**,
bukan cuma identity/data) — jadi begitu volume sudah pernah terisi, ia **menutupi binary p2pd
baru** yang ikut di-build ke image. Akibatnya rebuild + `up` biasa tetap menjalankan p2pd LAMA,
perubahan kode daemon seolah tak berpengaruh (jam terbuang mengira fix tak jalan). **Wajib
`docker compose -f docker-compose.yml down -v`** (buang volume) sebelum `up` lagi
tiap kali menguji perubahan kode daemon — konsekuensinya identity + DB ikut fresh (mulai dari
wizard), itu memang harga reset penuh.

`.dockerignore` **wajib meng-exclude `.dlabs/php-source-loader`** — artefak multi-GB di situ
membuat build context membengkak (2.4 GB+), tiap build jadi lama & boros. Pastikan tetap
ter-exclude saat menambah pattern ignore baru.

## Test-bed multi-peer di VPS/homelab (Linux host wajib)

Harness ini juga jadi test-bed **multi-peer P2P** (4 peer `peer-a`..`peer-d`) untuk uji
fitur DChat lintas beberapa peer DLabsOS sekaligus — cross-peer blob pull, sinkronisasi
kontak/nickname, pesan 1:1, dan grup terenkripsi. Jalankan lewat docker context ke mesin
**Linux** (VPS atau homelab, mis. `docker context use kemenpora-dev` / `homelab`), **bukan**
Docker Desktop macOS: di Docker Desktop macOS multi-container P2P gagal konek (NAT-hairpin
antar container di satu host Docker), sedangkan di Linux host container di satu bridge
saling dial via mDNS tanpa perlu presence eksternal — detail sebabnya di
[`docs/00-reference/70-docker-test-harness.md`](../../docs/00-reference/70-docker-test-harness.md).

Uji ganti kode daemon di harness ini tunduk pada gotcha volume di atas (`down -v` wajib).

### Alternatif murah: beberapa `p2pd` di satu Mac (bukan container)

Menjalankan 2–3 `p2pd` langsung (identity/config/DB terpisah, tanpa Docker) di satu mesin
tetap cara paling murah membuktikan alur P2P nyata untuk hal yang tidak butuh topologi
jaringan sungguhan. Tiga batasan yang selalu berlaku di setup ini:

- **Sinkronisasi dokumen (MergeDoc, `/docs/put` → `/docs/entries`) menyeberang dengan andal
  antar-daemon lokal**, hasilnya identik dengan pengujian container VPS — jadi kalau doc tak
  sampai di uji lokal, curigai bug harness/skrip dulu (dua kasus nyata: pemotongan URL
  ber-titik-dua, dan asersi yang meluluskan key yang tak ada), bukan langsung disimpulkan
  sebagai keterbatasan lingkungan.
- **Feed gossip tidak bisa diandalkan tersambung di setup ini** — `POST /mailbox/send` sampai
  dengan andal, tapi topic gossip sering tak pernah connect (`GET /presence/online` tetap
  kosong, `feed/inventory` penerima kosong walau kedua sisi sudah `feed/subscribe`). Rancang
  uji feed lewat pipeline ingest langsung; sisakan mailbox/doc untuk yang benar-benar perlu
  diuji lintas-node di setup ini. `online_peers` adalah turunan keanggotaan topic gossip, jadi
  **tak boleh** jadi syarat mengirim apa pun.
- **mDNS membuat SEMUA daemon lokal saling kenal**, termasuk daemon produksi `:3040`, dan
  menandainya `trusted` (pertemuan LAN). Topologi "A tidak kenal C" **tak bisa** ditegakkan di
  satu mesin dengan cara ini — kalau butuh itu, matikan node yang tak boleh menjawab, jangan
  andalkan daftar kontak.
- **Key vault dipakai bersama semua node & menulis ke `storage/licensing/keys/` produksi.** Uji
  yang butuh passphrase akan membuat envelope Argon2id sungguhan di lokasi produksi itu.
  Periksa dulu apakah envelope-nya sudah ada (jangan menimpa), dan hapus lagi sesudah uji.

## Batasan yang sengaja diterima

- **Bukan uji NAT/relay asli** — dua container di satu Docker host = alamat
  jaringan lokal sama, mirip catatan di `daemons/p2p/Dockerfile`. mDNS lokal
  (Docker bridge network) TERBUKTI jalan antar-container (lebih cepat dari relay
  publik) — tapi tetap bukan pengukuran hole-punch NAT sungguhan.
- PHP image = 8.4 (composer butuh `^8.3`), bukan 8.5 produksi — sama seperti
  `docker/Dockerfile`, bukan parity produksi penuh.
