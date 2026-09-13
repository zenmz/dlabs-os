# Harness Uji Docker (multi-peer)

Harness empat peer (`peer-a`…`peer-d`) untuk menguji fitur yang butuh lebih dari satu instalasi DLabsOS: P2P/DChat, DMarket lintas-node, DWallet replikasi pool.

- Compose: `docker-compose.yml` di **root repo** (varian HTTPS: `docker-compose.https.yml`).
- Tooling image: `.deploy/docker/` (`Dockerfile.base`, `Dockerfile.builder`, `entrypoint.sh`, `supervisord.conf`, `Caddyfile`) dan `Dockerfile` di akar. Tiga image satu garis keturunan: base → builder → hasil.
- Daemon yang ikut ke image **tidak** didaftar di Dockerfile — `php artisan daemon:build` membacanya dari blok `"daemon"` tiap manifest, jadi yang terbangun mengikuti paket yang ada di repo itu.
- Paket yang ikut juga tidak didaftar: `php artisan package:prune-noncore` membuang apa pun tanpa `"protected": true` sebelum classmap, daemon, dan aset dibangun (ADR-019).

Di dalam container tidak ada launchd dan `drunnerd` belum dipasang di image ini, jadi daemon DLabsOS dijalankan **Supervisor** — kebalikan dari host macOS, tempat Supervisor justru dipakai untuk proses per-project DWebEnv dan daemon dijalankan runner. `DaemonManager` hanya bisa `launchctl`, jadi jangan berharap `daemon:sync` bermakna di dalam container. Konsekuensi yang dinyatakan, bukan disembunyikan: `NodeCapabilities` melaporkan `daemon_runner: false` untuk node seperti ini, dan kiriman paket DChat **menolak** memasang paket ber-daemon di sana — paket itu akan terpasang mulus dan daemonnya tak pernah menyala, "berhasil" yang tak ada artinya.

## Volume storage menutupi binary daemon

Supervisor menjalankan `p2pd` dari `/app/storage/daemons/p2p/p2pd`, sementara compose mem-mount named volume `peer-*-storage` ke `/app/storage`. Named volume hanya diisi dari isi image **saat volume masih kosong**; sesudah itu mount menutupi apa pun yang ada di image pada path yang sama.

Akibatnya: setelah mengubah kode daemon, `compose build` + `up --force-recreate` akan tampak sukses tapi container tetap menjalankan binary **lama**. Gejalanya menyesatkan — route baru menjawab 404/405 walau kodenya benar dan terkompilasi, sehingga terbaca seperti bug routing.

**Aturan:** setiap kali kode daemon berubah — baik daemon core (`daemons/*/`) maupun daemon milik paket (`{paket}/daemon/{slug}/`) — uji harness wajib didahului `docker compose down -v` (buang volume) sebelum `up`. Verifikasi binary yang benar-benar jalan lewat perilaku/route barunya via `curl`, bukan dari keluaran "build sukses".

Laravel dan frontend tidak kena jebakan ini karena masuk image lewat layer (stage `deps`/`assets`), tidak lewat volume. Justru itu yang bikin sesi uji bisa "lolos" separuh: bagian web sudah baru, daemonnya belum.

## Machine-id hidup di volume, bukan di writable layer

Semua hot-key KeyVault licensing (root shares, operational-signer, buyer) di-wrap machine-bound ke `/etc/machine-id`. Kalau nilai itu berganti, key-key tersebut **tidak bisa di-unlock lagi** dan errornya berbunyi seperti passphrase salah padahal benar: RootPolicy pubkeys + cert di DB tetap utuh, tapi private key-nya mati — tak bisa issue, publish, atau approve, sementara guard "root sudah bootstrap" ikut memblokir bootstrap ulang.

Karena itu nilainya disimpan di `/app/storage/machine-id` (named volume `peer-*-storage`), dan `entrypoint.sh` menyalinnya ke `/etc/machine-id` tiap boot. `/etc` ada di writable layer, jadi tanpa penyimpanan di volume setiap recreate — termasuk `up --force-recreate` yang tak menyentuh volume sama sekali — melahirkan nilai baru.

- `DLABSOS_MACHINE_ID` mengesampingkan keduanya, untuk mesin yang nilainya mau dipegang dari luar.
- Container yang sudah hidup sebelum penyimpanan ini ada akan **memungut** nilai `/etc/machine-id` yang sedang dipakai alih-alih menerbitkan yang baru — menerbitkan yang baru di situ persis membunuh key yang ingin diselamatkan.
- **`down -v` tetap membuang machine-id** bersama seluruh volume. Itu memang artinya: node baru, identitas P2P baru, key lama tak relevan.

## Toolchain frontend ada di runtime

`dlabsos-base` membawa `node` + `npm` (disalin dari image `node:24-bookworm-slim` lewat stage pinjaman, karena `COPY --from` tak menerima variabel), `composer`, dan `git`. Bukan sisa build: node yang menerima paket kiriman harus bisa menjalankan `PluginLifecycle::steps()` sendiri, sebab paket di-pack sebagai **source** dan di-compile ulang oleh host tujuan (lihat alias `@dlabsos/*` di `vite.config.js`). Tanpa toolchain di runtime, plugin berjendela mendarat di filesystem tapi frontend-nya tak pernah ter-bundel.

`node_modules` ikut disalin ke runtime dari stage `assets`, bukan dipasang ulang dengan `npm ci` saat pemasangan: pemasangan tak boleh bergantung pada registry npm yang terjangkau, dan versinya wajib sama dengan yang membangun `public/build` di image. Yang ikut terbawa di dalamnya: `node_modules/.cache/laravel-vite-plugin/fonts` — `vite.config.js` memanggil `bunny()`, yang tanpa cache itu menjangkau `fonts.bunny.net` saat build. Terbukti: `docker run --rm --network none … npm run build` selesai bersih.

`node_modules` dan venv Python di-*prune* dari langkah `chown` stage runtime — masing-masing puluhan ribu file, dan seluruh proses supervisord jalan sebagai root (`user=root`), jadi keduanya cuma butuh baca+eksekusi.

Konsekuensinya image jadi ~2,6 GB (dari ~2,0 GB tanpa toolchain). Itu harga yang dipilih sadar supaya **jalur install tetap satu** (`PluginPackager::import()` → `PluginLifecycle`), bukan format paket kedua berisi aset pre-built yang chunk bersamanya (kernel, `@dlabsos/ui`, runtime Svelte, singleton `marked`) ber-hash beda tiap build.

## Server Octane diturunkan dari OS, dan tak boleh disetel di `.env`

`config/octane.php` menetapkan `server` dari `PHP_OS_FAMILY` — `frankenphp` di POSIX,
`roadrunner` di Windows (satu-satunya OS yang FrankenPHP tak punya build-nya). Tak ada
`OCTANE_SERVER` yang dibaca, dan menambahkannya kembali ke `.env` mana pun berarti
menghidupkan lagi kelas cacat di bawah.

Batas yang membuat ini penting: `octane:reload` memilih inspector-nya dari
`config('octane.server')`, **bukan** dari flag `--server=` yang dipakai supervisord saat
menyalakan. Kalau keduanya menyimpang, inspector RoadRunner mencari `rpcPort` di state file
yang ditulis FrankenPHP dan reload berakhir `Undefined array key "rpcPort"` — worker tak
dimuat ulang, manifest Vite lama tetap disajikan, dan halaman jadi **putih** karena bundle
yang dirujuknya sudah dihapus build baru. Langkah terakhir pemasangan paket dari node lain
adalah `RebuildAssetsJob` → `octane:reload`, jadi penyimpangannya muncul sebagai desktop
yang tak bisa dibuka sampai Octane di-restart dengan tangan.

Cara memeriksa bahwa yang disajikan memang yang ada —
`curl -s http://…:15758/ | grep -o 'assets/main-[A-Za-z0-9_-]*\.js'` harus menunjuk berkas
yang ada di `public/build/assets/` di dalam container.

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

## Susunan stage

Empat stage, dan yang membuatnya tak berurutan semua adalah pemisahan `source` dari `deps`:

| Stage | Isi |
|---|---|
| `source` | `composer install --no-dev`, pohon sumber, `package:prune-noncore` |
| `deps` | `dump-autoload` + `daemon:build` (cargo/go/venv) — `FROM source` |
| `assets` | `npm ci` + `vite build`, menyalin `plugins/`+`widgets/` dari **`source`** |
| `runtime` | pohon utuh dari `deps` + `public/build` **dan** `node_modules` dari `assets` |

`assets` menggantung pada `source`, bukan `deps`, jadi BuildKit menjalankan Vite **berbarengan** dengan build daemon alih-alih menunggu `cargo build --release` selesai. `runtime` tetap menyalin pohon dari satu jalur (`deps`) — jalur kedua berarti paket yang baru dipangkas bisa masuk lagi lewat pintu belakang.

## Pengetesan tidak ikut

Pipeline image **tak menjalankan test sama sekali** (ADR-038): `tests/` dikecualikan `.dockerignore`, composer dipanggil `--no-dev --no-scripts`, dan `tests/Feature/BuildExcludesTestsTest.php` menolak perintah test apa pun yang muncul di `Dockerfile`, `.deploy/`, atau `.gitea/workflows/`. Step "Pastikan tak ada paket non-core yang lolos" **bukan** pengecualian: ia memeriksa komposisi artefak yang baru jadi, sesuatu yang memang tak ada duanya di lokal.

Di lokal, lingkup test mengikuti yang disentuh (ADR-039): `composer test:core` untuk inti, `php artisan test plugins/{Nama}/Tests` untuk satu paket, `composer test` hanya kalau memang diminta.

## Build context

`.dockerignore` **wajib** mengecualikan seluruh `.dlabs/` — selain menyimpan artefak uji multi-GB di `php-source-loader/` (tanpa exclude, context membengkak 3GB+ dan transfer ke context remote memakan puluhan menit), folder itu memuat kredensial dan data kasus klien yang tak boleh menyeberang lewat image (ADR-015).

Build lewat `docker --context homelab` jauh lebih cepat daripada build lokal; container ujinya sendiri tetap bisa dijalankan di Docker lokal.

## Siapa yang membangun image yang dipakai

Yang terbit ke registry **tidak** dibangun dari laptop. `.gitea/workflows/build-image.yml` menjalankan `.deploy/build-docker.sh` di `act_runner` berlabel `vps-amd64` (ADR-020), lalu mendorong `git.dlabs.id/dlabs-os/core:latest` dan `:{sha-pendek}`.

`dlabsos-base:local` dan `dlabsos-builder:local` dibangun hanya kalau belum ada di mesin yang membangun; isinya berubah cuma saat versi PHP/Go/Rust diganti, dan untuk itu ada input `toolchain` di `workflow_dispatch` (bawaan `false`) — atau flag `--toolchain` kalau skripnya dipanggil tangan.

Runner-nya **mode host**, bukan `docker`: step berjalan langsung di shell VPS sehingga `docker build` memakai daemon dan cache BuildKit milik mesin itu. Cache itulah yang membedakan build kedua (menit) dari build pertama (jam) — mode `docker` membuangnya tiap run.

Runner VPS-nya 2 vCPU, dan itu ternyata cukup: build **dingin** pertama — base, builder, composer, seluruh daemon termasuk `cargo build --release` dengan LTO, sampai image jadi — selesai dalam **10 menit**. Batas waktu job Gitea default 3 jam, jadi jauh dari tepi; `timeout` runner diset 6 jam.

Langkah dorong-registry menuntut secret org **`REGISTRY_TOKEN`** berisi token ber-scope `write:package`: token ephemeral yang Gitea 1.23 berikan ke tiap run ditolak registry-nya sendiri (`docker login` → `unauthorized`). Tanpa secret itu build dan verifikasi tetap jalan, hanya langkah terakhirnya merah.

Build lokal di Mac tetap sah untuk menguji harness ini — hasilnya arm64, untuk mesin itu sendiri, dan tak didorong ke registry.
