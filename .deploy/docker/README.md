# Docker multi-peer — banyak instance DLabsOS untuk uji & deploy P2P/DChat

> **Tooling resmi project** (promosi 2026-07-31 dari `.dlabs/docker/` — konsep
> 3-image builder→deps→desktop sudah terbukti sejak 2026-07-23, sekarang
> dipakai juga untuk deploy nyata lintas mesin: local → homelab → VPS, bukan
> cuma bahan uji sekali pakai; menggantikan harness single-instance lama
> `docker/` yang sudah basi — dihapus, digantikan setup ini). Beda tujuan dari
> `daemons/p2p/Dockerfile` (uji NAT dua mesin beda jaringan, `--network host`).
> Harness ini: **dua+ instance DLabsOS lengkap di satu/banyak mesin**, tiap
> instance identity/DB/port sendiri, buat tes fitur DChat (call, PiP, toast,
> dsb), uji alur install → wizard "Welcome" → lock screen, & deploy multi-node
> tanpa repot bikin daemon+Laravel kedua manual tiap sesi (lihat catatan sesi
> 2026-07-23 di memory `project_dchat-refactor-paused.md` — sebelumnya ini
> dilakukan ad-hoc di scratchpad, sekarang jadi Docker resmi di `.deploy/docker/`
> + `docker-compose.yml` di root).

## Struktur

Pipeline build 3 image (builder → deps "ready deploy" → desktop "update cepat"):

- **`Dockerfile.builder`** — image toolchain (Go + Rust + Python), dibangun lokal
  sekali & jarang berubah, dipakai sebagai base compile daemon di `Dockerfile.deps`
  (biar iterasi tes cepat, tak install ulang toolchain tiap build).
- **`Dockerfile.deps`** — "ready deploy": 3 stage independen (`assets-deps`,
  `daemon-deps`, `deps`), tiap stage di-build terpisah via `--target` lalu
  di-tag sendiri. Isinya SEMUA dependency ter-install (`node_modules/`, cargo
  registry+target warm, go module cache, python venv, composer `vendor/`)
  sebagai **layer image sungguhan** — bukan `--mount=type=cache` BuildKit (lihat
  "Kenapa 3 image" di bawah). Cukup diulang saat lockfile dependency berubah.
- **`Dockerfile` (root)** — "update cepat": FROM ketiga tag `dlabsos-deps-*`,
  cuma replace source code terbaru + rebuild INCREMENTAL (tanpa network fetch)
  → runtime FrankenPHP+Octane+supervisord (app + daemon p2p jalan bareng dalam
  satu container, gantinya launchd produksi). Ini yang diulang tiap iterasi kode.
- **`supervisord.conf`** — proses dalam container: `octane`, `queue`,
  `p2pd` (selalu nyala), `metricsd`/`aichatd` (nonaktif default, lihat Batasan).
- **`entrypoint.sh`** — setup Laravel (key:generate, migrate, dst) +
  siapkan dir daemon, lalu start supervisord.
- **`.env.docker`** — template `.env` container.
- **`docker-compose.yml`** (root) — 4 peer siap pakai (`peer-a`..`peer-d`).

## Cara pakai

```bash
# 1) Builder image (sekali, atau tiap ganti versi toolchain di Dockerfile.builder)
docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker

# 2) Deps image "ready deploy" (sekali, atau tiap kali composer.lock/
#    package-lock.json/Cargo.lock/go.sum/requirements.txt berubah — dependency
#    baru). Dari root repo, 3 tag terpisah:
docker build -t dlabsos-deps-assets:local  -f .deploy/docker/Dockerfile.deps --target assets-deps  .
docker build -t dlabsos-deps-daemons:local -f .deploy/docker/Dockerfile.deps --target daemon-deps  .
docker build -t dlabsos-deps:local         -f .deploy/docker/Dockerfile.deps --target deps         .

# 3) Build image desktop "update cepat" (dipakai kedua peer, lihat komentar
#    docker-compose.yml) — ULANGI HANYA INI tiap ganti kode, tidak perlu
#    unduh ulang dependency apa pun.
docker compose -f docker-compose.yml build

# 4) Jalankan
docker compose -f docker-compose.yml up
```

### Kenapa 3 image, bukan 2

`--mount=type=cache` BuildKit itu cache LOKAL ke mesin builder — tidak ikut
`docker save`/push/pull. Kalau dependency (`vendor/`, `node_modules/`, cargo
`target/`, go module cache, python venv) cuma hidup di cache mount, pindah ke
mesin lain (atau registry image lintas-CI) berarti unduh ulang semua dari nol.
Memisahkannya jadi image `dlabsos-deps-*` tersendiri membuat dependency itu
benar-benar bagian **filesystem image** — portable, dan `Dockerfile` (root)
(tahap 3) tinggal `FROM` tag itu untuk compile **incremental** (cargo/go reuse
objek dependency dari `target/`/module-cache yang sudah warm, composer/npm cuma
verifikasi lock tanpa fetch ulang).

Trade-off yang diterima: image `dlabsos-deps-daemons:local` akan besar (cargo
`target/dockertest` warm bisa beberapa GB) — konsekuensi demi tujuan "tidak
unduh ulang dependency tiap build".

Buka di browser:
- **peer-a** → `http://localhost:15758` (Laravel), p2pd di `13040`
- **peer-b** → `http://localhost:15759` (Laravel), p2pd di `13040`

Keduanya diakses via hostname **`localhost`** (bukan `server.test`) → secure context
di Chrome → `crypto.subtle` & `navigator.mediaDevices` tersedia, call video/audio
bisa dites penuh (beda dari limitasi yang ditemukan saat tes ad-hoc via
`server.test`, lihat memory `project_dchat-refactor-paused.md`).

Tiap peer: DB SQLite + `storage/daemons/p2p` (identity.key, contacts.automerge,
conversations) persisten di named volume — restart container tidak mengganti
identity P2P atau data chat. Reset total satu peer: `docker compose ... down -v`
lalu `up` lagi (fresh identity + fresh DB, mulai dari wizard "Welcome").

Tambah peer ketiga dst: copy blok `peer-b` di `docker-compose.yml`, ganti nama
service + port (mis. `15760`/`13042`) + `P2P_ALLOW_ORIGIN`/`P2P_DAEMON_BASE_PUBLIC`
mengikuti port baru, dan volume baru.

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
  `supervisord.desktop.conf`.

## Daemon lain (metrics/ai-chat/DCode) — dibangun, tapi tidak auto-start

Semua daemon berdeklarasi manifest (`grep -rl '"daemon"' resources/js/widgets
app/Plugins daemons` — saat ini: `metrics`, `ai-chat`, `p2p`, dan dua daemon
plugin DCode `dcode`/`dcode-agent`) **dibangun ke image**, tapi cuma `p2pd` yang
`autostart=true` di `supervisord.desktop.conf` — sisanya `autostart=false`:

- **`metricsd`**: widget System Monitor **hardcode** `http://127.0.0.1:3030` di
  frontend (`resources/js/widgets/metrics/metricsStore.js:11`) — tak ada env
  override, jadi tak multi-peer-friendly apa adanya (peer kedua akan salah
  alamat). Kalau cuma jalankan **satu** peer & mau coba widget ini: publish port
  `13030:3030` di compose peer itu lalu
  `docker exec <container> supervisorctl start metricsd`.
- **`aichatd`**: butuh `CLAUDE_CODE_OAUTH_TOKEN` rahasia (lihat
  `daemons/ai-chat/.env.example`) — isi env di compose lalu
  `docker exec <container> supervisorctl start aichatd` kalau perlu.
- **`termd`/`dcode-agent`** (plugin DCode — mini code workbench + terminal PTY):
  di luar fokus harness ini (P2P/DChat), tapi binary/venv-nya sudah ter-build.
  `docker exec <container> supervisorctl start termd dcode-agent` kalau perlu
  dites juga.

Nyalakan semua sekaligus (kalau butuh desktop lengkap, bukan cuma DChat):
`docker exec <container> supervisorctl start metricsd aichatd termd dcode-agent`
(map/isi port & env yang relevan dulu sesuai poin di atas).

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
**Linux** (VPS atau homelab, mis. `docker context use p2ptest` / `homelab`), **bukan**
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
