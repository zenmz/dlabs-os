# Harness Uji Docker (multi-peer)

Harness empat peer (`peer-a`…`peer-d`) untuk menguji fitur yang butuh lebih dari satu instalasi DLabsOS: P2P/DChat, DMarket lintas-node, DWallet replikasi pool.

- Compose: `docker-compose.yml` di **root repo** (varian HTTPS: `docker-compose.https.yml`).
- Tooling image: `.deploy/docker/` (`Dockerfile.base`, `Dockerfile.builder`, `entrypoint.sh`, `supervisord.conf`, `Caddyfile`) dan `Dockerfile` di akar. Tiga image satu garis keturunan: base → builder → hasil.
- Daemon yang ikut ke image **tidak** didaftar di Dockerfile — `php artisan daemon:build` membacanya dari blok `"daemon"` tiap manifest, jadi yang terbangun mengikuti paket yang ada di repo itu.
- Paket yang ikut juga tidak didaftar: `php artisan package:prune-noncore` membuang apa pun tanpa `"protected": true` sebelum classmap, daemon, dan aset dibangun (ADR-019).

Di dalam container tidak ada launchd dan `drunnerd` belum dipasang di image ini, jadi daemon DLabsOS dijalankan **Supervisor** — kebalikan dari host macOS, tempat Supervisor justru dipakai untuk proses per-project DWebEnv dan daemon dijalankan runner. `DaemonManager` hanya bisa `launchctl`, jadi jangan berharap `daemon:sync` bermakna di dalam container.

## Volume storage menutupi binary daemon

Supervisor menjalankan `p2pd` dari `/app/storage/daemons/p2p/p2pd`, sementara compose mem-mount named volume `peer-*-storage` ke `/app/storage`. Named volume hanya diisi dari isi image **saat volume masih kosong**; sesudah itu mount menutupi apa pun yang ada di image pada path yang sama.

Akibatnya: setelah mengubah kode daemon, `compose build` + `up --force-recreate` akan tampak sukses tapi container tetap menjalankan binary **lama**. Gejalanya menyesatkan — route baru menjawab 404/405 walau kodenya benar dan terkompilasi, sehingga terbaca seperti bug routing.

**Aturan:** setiap kali kode daemon berubah — baik daemon core (`daemons/*/`) maupun daemon milik paket (`{paket}/daemon/{slug}/`) — uji harness wajib didahului `docker compose down -v` (buang volume) sebelum `up`. Verifikasi binary yang benar-benar jalan lewat perilaku/route barunya via `curl`, bukan dari keluaran "build sukses".

Laravel dan frontend tidak kena jebakan ini karena masuk image lewat layer (stage `deps`/`assets`), tidak lewat volume. Justru itu yang bikin sesi uji bisa "lolos" separuh: bagian web sudah baru, daemonnya belum.

## Recreate container membunuh key machine-bound

`entrypoint.sh` men-seed `/etc/machine-id` hanya kalau file itu masih kosong, dan file tersebut ada di writable layer container — bukan di named volume. Recreate container apa pun (termasuk `--force-recreate`) berarti layer baru, machine-id kosong, lalu di-generate ulang dengan nilai berbeda.

Semua hot-key KeyVault licensing (root shares, operational-signer, buyer) di-wrap machine-bound ke nilai itu. Sesudah machine-id berganti, key-key tersebut **tidak bisa di-unlock lagi** dan errornya berbunyi seperti passphrase salah padahal benar. RootPolicy pubkeys + cert di DB tetap utuh, tapi private key-nya mati: tak bisa issue, publish, atau approve — sementara guard "root sudah bootstrap" ikut memblokir bootstrap ulang.

**Urutan kerja yang benar:** selesaikan dulu SEMUA perubahan frontend/backend yang menuntut rebuild image, baru mulai setup crypto (bootstrap root, cert, key). Kalau terlanjur harus recreate saat key state sudah ada, satu-satunya jalan bersih adalah `down -v` lalu mengulang seluruh setup crypto dari nol — recreate saja tidak menyelamatkan apa pun.

## `network_mode: host` tidak dipakai

Jangan menambahkan `network_mode: host` ke compose sebagai upaya menembus NAT-hairpin antar container. Di Docker Desktop macOS, container jadi **sama sekali tak terjangkau** dari browser (`localhost:15758`/`15759` connection refused).

Sebabnya: Docker Desktop macOS menjalankan container di dalam VM Linux dengan network namespace sendiri. `network_mode: host` menaruh container di namespace VM itu, dan tanpa fitur beta "Enable host networking" (Settings → Resources → Network) dinyalakan manual plus restart Docker Desktop, port yang di-bind container tidak diteruskan ke `localhost` Mac. Di Linux native perilakunya transparan, di macOS tidak.

Yang tetap dipakai di compose adalah `sysctls: net.ipv6.conf.all.disable_ipv6=1` — itu menyelesaikan `pkarr_publish Network is unreachable`, masalah terpisah yang sering tertukar dengan NAT-hairpin.

## Batas: dua container di satu host bukan uji NAT traversal

Dua container di bridge network yang sama duduk di belakang NAT identik, sehingga discovery/hole-punch iroh gagal (`IPv4 address detected by QAD varies by destination`, relay `Ping timeout`). Topologi ini tidak merepresentasikan NAT traversal yang sebenarnya.

- **Boleh** dipakai untuk uji fitur satu sisi: layout, komponen UI, alur aplikasi per-node.
- **Tidak sah** dipakai untuk menyimpulkan konektivitas mesh dua arah di Docker Desktop macOS.
- Multi-container P2P **berjalan** di Docker host Linux (VPS) — di sana harness empat peer sah dipakai untuk verifikasi end-to-end.

## Akses dari browser mesin lain

Kalau harness dijalankan di homelab/VPS dan dibuka dari browser mesin lain, `PUBLIC_HOST` **wajib** di-set sebelum `up`:

```bash
PUBLIC_HOST=192.168.112.105 docker --context homelab compose up -d
```

Tanpa itu daemon tidak terjangkau dari browser, `myId` jadi `null`, dan DChat menjadi no-op senyap total (metrics/SSE ikut mati) tanpa satu pun pesan error. Detail gejala dan pembedaannya dari kasus lain ada di [`50-workspace/70-p2p/60-trust-resilience.md`](50-workspace/70-p2p/60-trust-resilience.md).

## Build context

`.dockerignore` **wajib** mengecualikan seluruh `.dlabs/` — selain menyimpan artefak uji multi-GB di `php-source-loader/` (tanpa exclude, context membengkak 3GB+ dan transfer ke context remote memakan puluhan menit), folder itu memuat kredensial dan data kasus klien yang tak boleh menyeberang lewat image (ADR-015).

Build lewat `docker --context homelab` jauh lebih cepat daripada build lokal; container ujinya sendiri tetap bisa dijalankan di Docker lokal.

## Siapa yang membangun image yang dipakai

Yang terbit ke registry **tidak** dibangun dari laptop. `.gitea/workflows/build-image.yml` menjalankan `.deploy/build-docker.sh --toolchain` di `act_runner` berlabel `vps-amd64` (ADR-020), lalu mendorong `git.dlabs.id/dlabs-os/core:latest` dan `:{sha-pendek}`.

Runner-nya **mode host**, bukan `docker`: step berjalan langsung di shell VPS sehingga `docker build` memakai daemon dan cache BuildKit milik mesin itu. Cache itulah yang membedakan build kedua (menit) dari build pertama (jam) — mode `docker` membuangnya tiap run.

Konsekuensi yang diterima: runner VPS 2 vCPU, dan `cargo build --release` dengan LTO dari cache dingin di sana memakan jauh lebih lama daripada di homelab. Batas waktu job Gitea sendiri default 3 jam; `timeout` runner sudah diset 6 jam, tapi batas instance yang menentukan.

Build lokal di Mac tetap sah untuk menguji harness ini — hasilnya arm64, untuk mesin itu sendiri, dan tak didorong ke registry.
