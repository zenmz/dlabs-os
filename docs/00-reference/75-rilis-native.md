# Rilis native — artefak bundle core

Jalur pemasangan DLabsOS di mesin **tanpa container**. Artefaknya membawa dependency,
aset, daemon, dan engine-nya sendiri, sehingga pemasangan mengonfigurasi alih-alih
mengompilasi.

Jalur container adalah dokumen tetangga: [`70-docker-test-harness.md`](70-docker-test-harness.md).
Keduanya memangkas paket dengan penanda yang sama (`"protected": true`) tapi lewat
mekanisme berbeda — image **menghapus** yang tak bawaan (`package:prune-noncore`),
bundle **menyalin** yang bawaan. Bedanya wajib: menghapus di pohon kerja mesin
pengembang menghilangkan paket yang sejak ADR-044 tak tercatat di repo core mana pun.

## Merakit

```bash
make bundle                                  # artefak untuk mesin ini (macOS: darwin-arm64)
make bundle-matriks                          # linux-amd64 + linux-arm64 + windows-amd64, di image bundler
php artisan core:bundle --target=linux-arm64 --target=windows-amd64
php artisan core:bundle --tanpa-daemon --tanpa-arsip   # periksa isi pohon, cepat
php artisan core:bundle --cache-daemon=/cache-target    # target/ Rust persisten
```

`--target` boleh diulang; sasaran dirakit **berurutan**, bukan paralel — ketiganya berbagi
satu registry cargo dan satu cache unduhan, dan dua rakitan yang berebut keduanya cuma saling
memperlambat sambil menambah cara baru untuk gagal.

### Cache kompilasi daemon

`--cache-daemon=DIR` menyimpan `daemons/p2p/target` di luar staging dan memindahkannya masuk
sebelum kompilasi. Foldernya dikunci per **sasaran + versi rustc + hash `Cargo.lock`**;
ketidakcocokan salah satunya = mulai dingin, bukan dipakai paksa. `--tanpa-cache-daemon`
mematikannya.

Prasyaratnya ada di tempat yang tak terduga: **`CoreBundle` mempertahankan mtime saat
menyalin pohon.** `copy()` menstempel waktu sekarang, dan cargo memutuskan apa yang perlu
dikompilasi ulang dari mtime — tanpa itu tiap staging tampak seluruhnya baru dan cache
sebesar apa pun tak pernah kena. Yang menjaga hasilnya tetap benar adalah fingerprinting
cargo, bukan aturan tambahan di sisi kita.

Cache registry cargo yang di-mount CI **bukan** padanannya: ia hanya menutup unduhan
dependency, bukan kompilasinya.

Terukur di darwin-arm64 (`core:bundle --tanpa-arsip`, seluruh rakitan):

| Rakitan | Waktu |
|---|---|
| cache kosong | 5 m 55 s |
| cache hangat, path staging sama | 1 m 18 s |
| cache hangat, path staging **dan** versi berbeda | 42 s |

Baris ketiga yang menentukan apakah ini berguna di CI: path staging di sana memuat label
versi, jadi tiap tag merakit di direktori yang berbeda. Cache-nya bertahan. Isi cache 816 MB.

Satu artefak melayani **satu** OS+arch. Yang memilih sintaks perintah build adalah HOST;
yang memilih token, env, engine, dan bentuk arsip adalah SASARAN. Pemisahan itu yang membuat
satu runner amd64 menerbitkan tiga zip sekaligus.

```
tag v*  ──┬── runner vps-amd64, SATU langkah, tiga sasaran berurutan
          │     ├── linux-amd64.tar.gz    native
          │     ├── linux-arm64.tar.gz    cross (gcc-aarch64 + rustup target)
          │     └── windows-amd64.zip     cross (mingw-w64 + unduhan PHP/rr/node Windows)
          │
          └── Mac (manual)
                └── darwin-arm64.tar.gz   `make bundle`, lalu dilampirkan ke rilis yang sama
```

**darwin tak bisa dirakit dari Linux** — macOS tak punya jalur cross-compile yang sah, jadi
ia satu-satunya yang tetap manual.

**Formatnya gzip, bukan zstd — dan itu diukur, bukan disukai.** Di Debian 11, Ubuntu 20.04,
Ubuntu 24.04, Rocky 9, dan Alpine yang baru dipasang, `tar` dan `gzip` ada di kelimanya
sementara `zstd` dan `xz` **tak ada di satu pun**. Artefak ber-zstd menuntut pemakainya
memasang alat lebih dulu — yaitu menuntut internet, persis hal yang artefak ini ada untuk
menghapus.

### Lantai kompatibilitas

Artefak Linux dibangun di **Debian bullseye** (glibc 2.31) — lihat ADR-048. Itu yang
menentukan mesin mana yang bisa memasangnya:

| Jalan | Tidak |
|---|---|
| Debian 11+, Ubuntu 20.04+, RHEL/Rocky 8+ | Alpine & distro musl lain |
| | 32-bit apa pun |

Lantainya ditentukan mesin PEMBANGUN, bukan mesin pemasang, dan gejalanya keras: binary
yang dibangun di glibc lebih baru gagal start dengan `GLIBC_2.xx not found`. FrankenPHP
sendiri **tidak** terikat itu — ia binary static yang terbukti jalan di Alpine sekalipun —
yang mengikat tinggal `p2pd` (Rust) dan `runtime/node`.

`--staging` yang menunjuk ke dalam `base_path()` **ditolak**, termasuk yang menyamar
lewat `..`. Perakitan hanya pernah membaca pohon kerja.

## Isi artefak

| Bagian | Catatan |
|---|---|
| Pohon core | `app/`, `config/`, `resources/`, `routes/`, `daemons/`, plus `plugins/`+`widgets/` yang bertanda `"protected": true` |
| `vendor/` | `composer install --no-dev --optimize-autoloader`, dijalankan di staging |
| `node_modules/` | versi **persis** yang membangun `public/build`; ia ikut karena pemasangan paket kiriman menjalankan `npm run build` di mesin tujuan |
| `public/build/` | hasil `npm run build` |
| `storage/daemons/{slug}/` | binary daemon yang **sudah** dikompilasi |
| `frankenphp` | di akar, bukan di `runtime/` — Octane mencarinya di sana |
| `runtime/` | `node` + `npm-cli/`, `composer.phar`, shim `php`/`composer`/`npm`/`npx`, `periksa-keutuhan.php` |
| `runtime/pywheels/` | wheel dependency daemon Python untuk sasaran ini — lihat "Daemon Python" |
| `storage/daemons/drunner/units.d/` | unit sidecar Laravel, plus dropin repo yang lolos kelayakan |
| `MANIFEST.json` | os, arch, versi, commit, daftar daemon, sha256 engine & binary |
| `install.sh` / `install.ps1` | installer artefak |
| `README.md` | cara pasang + batas yang berlaku untuk artefak itu |

Yang tak pernah ikut: `tests/`, `.git`, `.env`, `database/database.sqlite`, `storage/`
milik mesin perakit, `target/`, `.venv`, `node_modules` di dalam paket.

## Engine yang dibawa, dan kenapa

`frankenphp` adalah server HTTP **dan** PHP CLI: `./frankenphp php-cli artisan …`.
Instalasi hasil bundle karena itu tak menuntut PHP sistem sama sekali — tak ada
Homebrew di jalur kritisnya.

`runtime/` bukan pelengkap. Memasang paket kiriman menjalankan `PluginLifecycle::steps()`
**di mesin tujuan**, karena paket dikirim sebagai source; tanpa toolchain itu, plugin
berjendela mendarat di filesystem tapi frontend-nya tak pernah ter-bundel.

Langkah-langkah itu memanggil `composer`, `npm`, dan `php` sebagai perintah **telanjang**
lewat PATH, jadi `runtime/` berisi shim untuk ketiganya dan `PluginLifecycle::buildPath()`
menaruh direktori itu paling depan saat ia ada. Shim ditulis relatif terhadap dirinya
sendiri — artefak dibongkar ke mana saja, jadi tak ada path absolut yang boleh tertanam.

Semuanya bekerja dari `vendor/` dan `node_modules/` yang sudah ada, jadi pemasangan paket
tak menuntut jaringan. Yang membuat `npm run build` ikut lulus tanpa jaringan:
`node_modules/.cache/laravel-vite-plugin/fonts`, karena `vite.config.js` memanggil
`bunny()` dan tanpa cache itu ia menjangkau `fonts.bunny.net`.

**Batas yang menempel pada engine ini:** di bawah `frankenphp php-cli`, konstanta
`PHP_BINARY` **kosong**. Composer menurunkan `@php` untuk script post-autoload-dump dari
konstanta itu — bukan dari PATH — lalu menyusun perintah cacat yang gagal dengan
"Invalid working directory specified, allow_url_fopen=1 does not exist". Karena itu
langkah composer memakai `--no-scripts` dan `package:discover` dipanggil sebagai langkah
tersendiri. Shim `php` tidak menolong di sini, dan tak ada gunanya mencoba.

## Lintas-arch: apa yang diunduh, apa yang dikompilasi

Sasaran **native** memakai binary mesin perakit — sudah ada, sudah terbukti jalan. Sasaran
**lintas-arch** tak punya pilihan itu:

| Bagian | Native | Lintas-arch |
|---|---|---|
| engine | binary host (`frankenphp` di akar repo / PATH) | diunduh: `frankenphp-linux-{x86_64\|aarch64}`, atau — untuk Windows — PHP resmi Windows + `rr.exe` |
| `node` + `npm` | binary host | diunduh per-sasaran dari nodejs.org |
| `composer.phar` | host | host (netral platform) |
| daemon Go | `go build` | `go build` dengan env `GOOS`/`GOARCH` — perintahnya **tak berubah** |
| daemon Rust | `cargo build --release` | env `CARGO_BUILD_TARGET` + linker cross; salinannya lewat token `{CARGO_OUT}` |
| `node_modules` | sekali | **dua fase** — lihat di bawah |

Unduhan di-cache lintas-rakitan (`--cache`, di CI sebuah volume) dan diverifikasi terhadap
`Content-Length`: berkas yang sudah ada tapi ukurannya tak cocok **diunduh ulang**. Unduhan
terpotong adalah kegagalan termahal di jalur ini — ia lolos sampai mesin pemakai lalu SIGSEGV.

### `node_modules` dua fase, dan urutannya mengikat

Pohon node memuat paket native per-OS/arch (`@rolldown/binding-*`, `@tailwindcss/oxide-*`,
`lightningcss-*`). Yang dipasang untuk sasaran **tak bisa** membangun aset di mesin perakit;
yang dipasang untuk host **tak berguna** di mesin pemakai saat ia memasang paket kiriman.
Jadi: `npm ci` host → `npm run build` → tukar ke `npm ci --os=… --cpu=…` sasaran.

`node_modules/.cache/laravel-vite-plugin/fonts` diselamatkan melintasi pertukaran itu. Ia
lahir dari build fase pertama, dan tanpanya `npm run build` di mesin pemakai menjangkau
`fonts.bunny.net` — yaitu menuntut internet, hal yang artefak ini ada untuk menghapus.

### Windows tak dapat FrankenPHP

FrankenPHP tak punya build Windows, jadi artefak Windows membawa **folder PHP resmi Windows
utuh** (php.exe menuntut DLL runtime dan `ext/` di sampingnya — menyalin php.exe sendirian
menghasilkan berkas yang ada dan tak bisa jalan) plus `rr.exe` sebagai server Octane
(ADR-046). Shim-nya `.cmd` ber-`%~dp0`, bukan skrip `sh`.

## Konfigurasi nol

Pemasangan tak mengajukan satu pertanyaan pun. `php artisan env:init` yang mengisi `.env`,
dipanggil kedua installer supaya aturan "kunci mana yang wajib" tak hidup di dua tempat.

| Kunci | Dari mana |
|---|---|
| `APP_KEY` | `key:generate` |
| `REVERB_APP_ID/KEY/SECRET` | digenerate acak per instalasi |
| `AICHAT_MCP_TOKEN` | digenerate acak |
| `APP_URL` | diturunkan dari port instalasi |
| relay · presence · nickname P2P | **bukan `.env`** — `Setting` di DB, disetel lewat UI (`P2pService`) |

`env:init` **idempoten**, dan itu batas yang ditegakkan: nilai yang sudah dikonfigurasi tak
pernah ditimpa. Menjalankan ulang installer di instalasi yang hidup tak boleh menerbitkan
kredensial Reverb baru (memutus tiap tab yang tersambung) apalagi APP_KEY baru (membuat
tiap envelope KeyVault tak bisa dibuka lagi). Sebuah kunci dianggap belum dikonfigurasi
kalau kosong **atau** masih sama persis dengan nilainya di `.env.example` — tanpa syarat
kedua, `APP_URL=http://localhost` yang cuma placeholder akan dihitung sebagai pilihan orang.

Kredensial nyata dikosongkan dari `.env.example` yang ikut artefak (`UNSPLASH_ACCESS_KEY`):
di repo itu satu hal, di artefak rilis ia jadi kredensial yang ikut ke tiap mesin yang
memasang DLabsOS.

Zero-config berlaku **pada port bawaan**. `p2pd` meng-allow `localhost:5758`,
`127.0.0.1:5758`, dan `server.test:5758` secara bawaan; port lain menuntut
`--allow-origin` sendiri.

### Broadcast: konfigurasi runtime, bukan build-time

Browser menerima konfigurasi Reverb lewat payload `window.__DLABS_BOOT__`
(`DesktopController`), bukan lewat `import.meta.env.VITE_REVERB_*`. Nilai VITE dipanggang
ke bundle saat `npm run build`, sementara artefak rilis dibangun di mesin lain daripada
yang memasangnya — yang dipanggang tak akan pernah cocok dengan kredensial yang dipakai
server, dan gejalanya bukan galat melainkan sinkronisasi antar-tab yang diam. Hanya app
key yang menyeberang; secret tak pernah. Tanpa kunci, payload-nya `null` dan `echo.js`
sengaja tidak menginstansiasi Echo sama sekali — Pusher melempar "You must pass your app
key" kalau tetap diinstansiasi, dan itu meruntuhkan seluruh boot desktop jadi layar kosong.
Lihat ADR-050.

## Satu layanan tingkat-OS

Instalasi hasil bundle mendaftarkan **satu** hal ke OS: `drunnerd`.

```bash
php artisan runner:install              # launchd | systemd user | Task Scheduler
php artisan runner:install --dry-run    # cetak descriptor, jangan sentuh service-manager
php artisan runner:install --uninstall
```

Perintah ini menurunkan path dari `base_path()`, menggantikan penyalinan tangan
`deploy/launchd/com.dlabs.server-test.runner.plist` yang menghardcode satu path absolut
dan karena itu hanya benar di satu mesin.

Ia **tidak** lewat `App\Support\Daemon\ServiceManager`, dan itu bukan duplikasi yang
kelewat. Dua sebabnya sama-sama senyap:

1. **Namespace.** Ketiga `ServiceManager` menurunkan `installedSlugs()` dari prefix
   descriptor-nya, dan orphan sweep di `DaemonManager::sync()` melepas tiap slug yang
   tak ada di `discover()`. Runner tak pernah ada di `discover()` — manifestnya sengaja
   tanpa blok `"daemon"` supaya ia tak mengawasi dirinya sendiri — jadi prefix yang sama
   berarti `sync()` berikutnya mencabut pengawas seluruh mesin, dan melaporkannya
   sebagai "orphan → dilepas".
2. **Semantik restart.** Descriptor daemon memakai `KeepAlive {SuccessfulExit: false}`;
   runner memakai `KeepAlive` polos (`Restart=always` di systemd). Yang di bawah runner
   adalah seluruh daemon DLabsOS, jadi runner yang keluar dengan kode 0 harus tetap
   dibangkitkan — kalau tidak, mesin tertinggal tanpa pengawas tanpa satu pun tanda.

Proses lain — Octane, queue worker, `p2p:listen`, Reverb — dijalankan runner sebagai
dropin di `storage/daemons/drunner/units.d/` yang **di-generate `core:bundle` ke dalam
artefak**, bukan di-commit ke pohon repo. Dropin yang di-commit akan ditemukan
`drunnerd` di mesin pengembang dan menyalakan Octane kedua di samping yang dijalankan
launchd lewat `deploy/service.sh` — dua proses berebut port 5758, yang tak berteriak
sama sekali.

### Dropin repo: yang ikut artefak dipilih per-dropin

`daemons/drunner/units.d/*.json` adalah dropin milik **repo**, dan tak semuanya berlaku di
instalasi hasil artefak. Yang memutuskan dua penyaring, bukan satu aturan yang menyapu
sekaligus (ADR-054):

| Penyaring | Menjawab |
|---|---|
| `"bundle": false` di dropin | unit yang mekanismenya memang tak ada di instalasi artefak — dipakai `core-self-update`, yang bekerja lewat git sementara artefak tak membawa `.git` |
| perintah artisan-nya harus ada di `artisan list --raw` pohon staging | unit milik paket non-bawaan — `dmigrasi-vpn-jaga` memanggil perintah yang tak ikut artefak, dan ia oneshot bercron: gagal tiap menit, selamanya |

Yang lolos **ditulis ulang argv PHP-nya** ke `{ROOT}/frankenphp php-cli` (atau
`{ROOT}/runtime/php.exe`). `unit.RuntimePath` drunnerd adalah PATH tetap bergaya Homebrew,
jadi dropin ber-`php` telanjang gagal spawn di instalasi bundle — bukan menghasilkan galat
pemasangan, melainkan unit yang tak pernah menyala.

## Daemon Python: wheel ikut, venv tidak

venv **tak bisa** ikut artefak: `pyvenv.cfg` dan tiap shebang `bin/` memuat path absolut
mesin perakit, jadi ia tak bisa dipindah dengan jujur. Yang ikut adalah **wheel**-nya, di
`runtime/pywheels/`, diunduh saat merakit untuk tag platform sasaran dan untuk python
3.11/3.12/3.13. `DaemonManager` menyuntikkan `PIP_NO_INDEX` + `PIP_FIND_LINKS` ke langkah
build daemon ber-`runtime: python`, jadi `daemon:sync` memasang tanpa menyentuh jaringan —
dan manifest paket tak perlu tahu artefak rilis itu ada.

**Batas yang tetap berlaku:** python3 masih dituntut ada di mesin pemakai. `PIP_NO_INDEX`
berarti pemasangan itu **offline sungguhan** — penafsir di luar tiga versi di atas tak jatuh
kembali ke jaringan, ia **gagal** dengan "No matching distribution found" dari pip. Itu
dipilih dengan sadar: artefak ini ada untuk menghapus tuntutan jaringan, dan jalur yang
diam-diam menariknya kembali adalah kegagalan yang lebih buruk daripada pesan galat. Yang
butuh jaringan menjalankan `pip install` sendiri di venv itu.

Satu-satunya jalan menghapus tuntutan python3 adalah membungkus daemonnya jadi binary
tunggal — tak bisa di-cross-compile, jadi ia harus dibangun di tiap sasaran. Belum
dikerjakan.

## Keutuhan dan asal-usul

Dua hal berbeda, dan artefak ini memisahkannya:

| | Membuktikan | Dijalankan | Menuntut |
|---|---|---|---|
| `runtime/periksa-keutuhan.php` | engine & tiap binary daemon cocok dengan sha256 di `MANIFEST.json` — **bukan seluruh pohon**; MANIFEST memang hanya menyidik keduanya | `install.sh`/`install.ps1`, sebelum apa pun disentuh | tak ada — PHP-nya dibawa artefak |
| `core:bundle-inspect <artefak>` | kelengkapan berkas wajib, magic bytes binary engine (PE Windows, ELF, Mach-O), sintaks skrip (`install.ps1`, `install.sh`, `%~dp0`), dan ketiadaan sisa build (`target/`, `.venv/`, `tests/`) | sebelum tanda tangan / CI release gate | PHP CLI / artisan mesin pengembang |
| `core:bundle-verify <artefak>` | artefak ini benar terbit dari pemegang cert release-signer | tangan | mesin yang sudah memegang RootPolicy |

```bash
php artisan core:bundle-inspect storage/app/bundles/dlabsos-core-v1-windows-amd64.zip
php artisan core:bundle-sign storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz --cert-id=…
php artisan core:bundle-verify storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz
```

Penandatanganan **bukan** langkah `core:bundle`, dan itu keputusan: membuka key menuntut
passphrase di depan orang, jadi menyelipkannya ke perakitan berarti CI memegang key
penandatangan rilis. CI merakit tanpa tanda tangan; manusia yang menandatangani sesudahnya,
di mesin yang memegang vault-nya. Tanda tangannya detached — `<artefak>.sig.json` di
samping arsipnya.

Konsekuensi yang disebut apa adanya: **pemasangan pertama di mesin kosong tak bisa
memverifikasi asal-usul** — ia belum punya RootPolicy untuk memeriksanya. Di sana artefak
tetap sekuat kanal yang mengantarkannya, dan yang dilakukan installer cuma memeriksa
keutuhan.

## Server Octane per-OS

`config/octane.php` menetapkan `server` dari `PHP_OS_FAMILY`: `frankenphp` di POSIX,
`roadrunner` di Windows — satu-satunya OS yang FrankenPHP tak punya build-nya. Tak ada
`OCTANE_SERVER` yang dibaca; batas yang membuatnya penting ada di
[`70-docker-test-harness.md`](70-docker-test-harness.md#server-octane-diturunkan-dari-os-dan-tak-boleh-disetel-di-env).

## Penerbitan

| Target | Siapa yang merakit |
|---|---|
| `linux-amd64` | CI, runner `vps-amd64` — native |
| `linux-arm64` | CI, runner yang sama — cross (`gcc-aarch64-linux-gnu` + rustup target) |
| `windows-amd64` | CI, runner yang sama — cross (mingw-w64 + unduhan PHP/rr/node Windows) |
| `darwin-arm64` | **manual** dari mesin Mac (`make bundle`), lalu dilampirkan ke rilis yang sama |

Ketiga sasaran CI dirakit di **satu langkah, berurutan** (`.gitea/workflows/build-bundle.yml`),
lalu tiap artefak diperiksa `.deploy/periksa-artefak.sh` sebelum dilampirkan ke rilis tag `v*`.
Skrip pemeriksa tinggal di repo, bukan di YAML, supaya bisa dijalankan tangan terhadap artefak
lokal — tiga positif-palsu di pemeriksaan itu ketahuan persis karena dijalankan terhadap
artefak nyata.

Image bundler dibangun terpisah dari image container:

```bash
docker build -t dlabsos-bundler:local -f .deploy/docker/Dockerfile.bundler .deploy/docker
```

## Windows

Zip Windows dirakit **dari Linux**, di image bundler yang sama (ADR-049) — container
Windows menuntut host Windows, jadi runner Linux tak bisa membangunnya, tapi sebagian
besar isinya memang tak perlu Windows:

```
UNDUHAN PREBUILT                        CROSS-COMPILE
  PHP for Windows   windows.php.net       drunnerd.exe   GOOS=windows, pure Go
  node.exe          nodejs.org            metricsd.exe   GOOS=windows, pure Go
  rr.exe            rilis RoadRunner      p2pd.exe       Rust x86_64-pc-windows-gnu
  composer.phar     netral platform                      + mingw-w64
  vendor/           netral platform
```

`p2pd` layak dicoba karena pohon dependency-nya bersih dari yang biasa menggagalkan
cross-compile: `ring` sebagai backend kripto (bukan `aws-lc-sys`), `reqwest` dengan
`rustls-tls` dan tanpa fitur bawaan — jadi tak ada OpenSSL, `bindgen`, maupun `cmake` di
seluruh 429 crate. Daemon Go bebas cgo karena memakai `modernc.org/sqlite`.

**Gerbang terbitnya kelengkapan.** Kalau satu binary saja tak jadi — termasuk
`node_modules` yang harus ditarik dengan `npm ci --os=win32 --cpu=x64` — tak ada artefak
Windows yang diterbitkan sama sekali. Zip yang jalan "kecuali P2P/DChat" adalah instalasi
yang gagal di fitur yang justru membedakan DLabsOS, dan gagalnya baru terasa jauh sesudah
pemasangan.

Pembuktian runtime **ditunda ke mesin Windows nyata**; sampai itu artefaknya bertanda
BELUM DIUJI. Wine tidak dijadikan gerbang — ia bukan Windows, jadi lulusnya tak
membuktikan hal yang menentukan.

## Yang sudah dibuktikan

Artefak `linux-arm64` dipasang di lima OS yang baru dipasang, tiap container
**`--network none`** dan tanpa `php`/`node`/`npm`/`composer`/`go`/`cargo` sama sekali:

| OS | Pemasangan | `/up` |
|---|---|---|
| Debian 11 | 32 s | OK |
| Ubuntu 20.04 | 31 s | OK |
| Ubuntu 24.04 | 31 s | OK |
| Rocky 9 | 31 s | OK |
| Alpine | **gagal** | — |

Di Debian 11 seluruh rantainya diperiksa sampai ujung: enam unit berjalan di bawah satu
`drunnerd` (`app-http`, `app-queue`, `app-p2p-listen`, `app-reverb`, `p2p`, `metrics`),
`/` menyajikan halaman yang merujuk aset yang benar-benar ada, dan `p2pd /healthz` hijau.
`ai-chat` mati — itu yang dirancang: venv-nya memang tak ikut artefak.

**Alpine gagal di baris PERTAMA**, bukan karena glibc: `install.sh` ber-shebang
`#!/usr/bin/env bash` dan Alpine tak punya bash. Jadi batas musl belum pernah benar-benar
teruji — ia cuma belum pernah sampai ke sana. Yang sudah pasti: FrankenPHP static-nya
sendiri jalan di Alpine.

## Batas yang berlaku

- **venv daemon Python tak ikut artefak; wheel-nya ikut.** Virtualenv memuat path absolut
  di `pyvenv.cfg` dan tiap shebang `bin/`, jadi ia tak bisa direlokasi — karena itu
  `core:bundle` melewatinya sejak awal (`daemon:build --lewati-runtime=python`) alih-alih
  membangun lalu membuang. Ia juga tak bisa dibangun di sana: image bundler berbasis
  bullseye membawa Python 3.9, sementara `claude-agent-sdk` menuntut yang lebih baru.
  `daemon:sync` membangun venv-nya di mesin tujuan dari `runtime/pywheels/` — tanpa
  jaringan, tapi **tetap menuntut python3**, dan penafsir di luar 3.11/3.12/3.13 GAGAL
  alih-alih menarik dari jaringan. `aichatd` memang tak aktif secara bawaan.
- **Symlink tak pernah ikut artefak.** `public/storage` menunjuk path absolut mesin
  perakit; installer membuatnya ulang dengan `storage:link`.
- **Instalasi kedua di satu mesin menuntut port & nama sendiri.** `p2pd` (3040),
  `metricsd` (3030), Reverb, dan runner (3034) memakai alamat tetap, jadi instalasi kedua
  yang dibiarkan apa adanya akan crashloop di keempatnya. `install.sh` menerima
  `DLABSOS_RUNNER_LABEL` dan `DLABSOS_RUNNER_ADDR` untuk runner-nya — yang terakhir
  sekaligus menulis `DRUNNER_URL` ke `.env`, karena alamat itu dipakai dua pihak: runner
  mengikatnya, dan Laravel menghubunginya. Port daemon lain disetel sendiri lewat `.env`.
- **Mesin tanpa service-manager tetap dipasang, tapi runner tak didaftarkan.** Container
  Linux tak punya systemd; `runner:install` menulis descriptor-nya, mencetak perintah
  manual lengkap, dan pemasangan tetap sukses. Yang tak boleh terjadi adalah diam.
- **Pemasangan pertama memeriksa keutuhan, bukan asal-usul.** `core:bundle-sign` /
  `core:bundle-verify` membuktikan artefak terbit dari pemegang cert release-signer, tapi
  verifikasinya menuntut mesin yang sudah memegang RootPolicy. Di mesin kosong artefak
  tetap sekuat kanal yang mengantarkannya.
- **Tak ada update inkremental.** Tiap artefak penuh.
