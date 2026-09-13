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
php artisan core:bundle                      # artefak ke storage/app/bundles
php artisan core:bundle --versi=1.4.0 --out=/tmp/rilis
php artisan core:bundle --tanpa-daemon --tanpa-arsip   # periksa isi pohon, cepat
```

Artefak selalu untuk **OS + arsitektur mesin yang merakitnya**, dan tak ada opsi untuk
mengubahnya: daemon dikompilasi native (cross-compile Rust ditolak, ADR-040) dan engine
yang dibawa adalah binary host. Satu artefak tak pernah melayani dua OS.

```
dlabsos-core-{versi}-{os}-{arch}.tar.zst     # darwin, linux (tar.gz kalau zstd tak ada)
dlabsos-core-{versi}-windows-amd64.zip
```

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
| `runtime/` | `node` + `npm-cli/`, `composer.phar`, dan shim `php`/`composer`/`npm`/`npx` |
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

## Server Octane per-OS

`config/octane.php` menetapkan `server` dari `PHP_OS_FAMILY`: `frankenphp` di POSIX,
`roadrunner` di Windows — satu-satunya OS yang FrankenPHP tak punya build-nya. Tak ada
`OCTANE_SERVER` yang dibaca; batas yang membuatnya penting ada di
[`70-docker-test-harness.md`](70-docker-test-harness.md#server-octane-diturunkan-dari-os-dan-tak-boleh-disetel-di-env).

## Penerbitan

| Target | Siapa yang merakit |
|---|---|
| `linux-amd64` | CI, runner `vps-amd64` (`.gitea/workflows/build-bundle.yml`), terbit sebagai lampiran rilis pada tag `v*` |
| `darwin-arm64` | manual dari mesin Mac (`make bundle`) — tak ada runner Mac |
| `windows-amd64` | **belum diterbitkan** |

## Windows

Jalurnya ditulis tapi belum pernah diterbitkan atau diuji. Yang sudah ada: deteksi
server Octane, `install.ps1`, `WindowsServiceManager` lewat Task Scheduler (ADR-040),
port Windows `drunnerd`, dan blok `"windows"` di manifest daemon (ADR-021).

Yang dibutuhkan untuk menuntaskannya: mesin/runner Windows untuk merakit artefaknya,
binary `rr.exe` RoadRunner di `runtime/`, dan PHP untuk Windows — FrankenPHP tak punya
build di sana, jadi `frankenphp php-cli` tak tersedia dan `install.ps1` jatuh ke
`runtime/php.exe`. Lalu verifikasi pendaftaran `schtasks`.

## Batas yang berlaku

- **venv daemon AI chat tak ikut artefak.** Virtualenv Python memuat path absolut di
  shebang dan `pyvenv.cfg`, jadi ia tak bisa direlokasi. `daemon:sync` membangunnya saat
  pasang kalau `python3` ada; `aichatd` memang tak aktif secara bawaan.
- **Instalasi kedua di satu mesin menuntut port & nama sendiri.** `p2pd` (3040),
  `metricsd` (3030), Reverb, dan runner (3034) memakai alamat tetap, jadi instalasi kedua
  yang dibiarkan apa adanya akan crashloop di keempatnya. `install.sh` menerima
  `DLABSOS_RUNNER_LABEL` dan `DLABSOS_RUNNER_ADDR` untuk runner-nya — yang terakhir
  sekaligus menulis `DRUNNER_URL` ke `.env`, karena alamat itu dipakai dua pihak: runner
  mengikatnya, dan Laravel menghubunginya. Port daemon lain disetel sendiri lewat `.env`.
- **Artefak tak ditandatangani.** `MANIFEST.json` membawa sha256 engine dan tiap binary
  daemon; penandatanganan lewat `app/KeyVault/` belum ada.
- **Tak ada update inkremental.** Tiap artefak penuh.
