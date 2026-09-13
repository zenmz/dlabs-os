# DLabsOS

Desktop personal **single-user** di browser: window manager Svelte di `/`, dengan app
(plugin) dan surface (widget) yang bisa dipasang dan dicopot satu per satu. Control plane-nya
Laravel di localhost macOS.

> Bukan multi-tenant. Bukan remote. Localhost, satu mesin, satu user — tak ada auth,
> RBAC, atau tenancy, dan itu keputusan (ADR-001), bukan kekurangan.

---

## Isi repo ini

Repo ini **core**: kernel desktop + paket bawaan. Paket bawaan ditandai `"protected": true`
di manifestnya — ia dikirim bersama core dan jadi jalur pemulihan, jadi tak bisa dicopot.

**Paket custom punya repo sendiri** di org [`dlabs-os`](https://git.dlabs.id/dlabs-os), satu
repo per paket. Isi repo = isi folder terpasang = isi `.zip`-nya, jadi memasangnya untuk
dikembangkan cukup:

```bash
git clone git@git.dlabs.id:dlabs-os/{Nama}.git plugins/{Nama}
npm run build && php artisan octane:reload
```

Nama foldernya **wajib** sama dengan nama repo: namespace PSR-4 diturunkan dari nama folder,
dan salahnya senyap — paket terbaca di manifest tapi providernya tak pernah jalan. Untuk mesin
pemakai (bukan pengembang), jalurnya `plugin:pack` → `.zip` → `plugin:install`.

Daftar app yang terpasang **tidak** ditulis di dokumen mana pun: katalognya filesystem
(`plugins/*/manifest.json`), dan itu ditegakkan `tests/Feature/DocsBoundaryTest.php`.

---

## Stack

- **Backend**: Laravel 13 (PHP 8.3+), Octane/FrankenPHP di `:5758`, SQLite (`database/database.sqlite`)
- **Frontend**: Svelte 5 island architecture (bukan Inertia) + Tailwind CSS 4, Vite
- **Test**: Pest 4 — `tests/` untuk inti, `plugins/*/Tests/` untuk paket
- **Daemon**: semua dijalankan `drunnerd` (Go, `daemons/drunner/`), yang memindai manifest
  sendiri sehingga paket yang dipasang menyala tanpa langkah manual. Kernel P2P `p2pd`
  (Rust + iroh, `daemons/p2p/`) selalu hidup. Daemon milik paket tinggal **di dalam
  paketnya** (`{paket}/daemon/{slugDaemon}/`); artefak build per-mesin di
  `storage/daemons/{slug}/`.

---

## Quick Start

Clone bersih, sekali saja:

```bash
composer install && npm install
cp .env.example .env && php artisan key:generate   # tanpa ini seluruh test berbunyi
                                                   # "No application encryption key"
touch database/database.sqlite && php artisan migrate
```

Sesudah itu:

```bash
composer run dev   # artisan serve + queue:listen + pail + vite, satu jendela
composer test      # Pest — inti + seluruh paket terpasang
npm run build      # wajib bersih setiap kali menyentuh Svelte/CSS
```

Sesudah `npm run build` di mesin yang memakai Octane: `php artisan octane:reload`, kalau
tidak halamannya kosong.

### Fresh install dari sumber (mesin pengembang, macOS)

```bash
./bin/install.sh
```

Script idempotent: pasang Homebrew packages, bootstrap Laravel, layani dirinya lewat launchd,
dan tulis entry `/etc/hosts`. Ia merakit dari sumber — `composer install`, `npm install`, lalu
kompilasi tiap daemon — jadi ia menuntut toolchain lengkap dan waktu.

> ⚠️ Di mesin yang sudah jalan production: **jangan** jalankan `install.sh` tanpa review —
> ia idempotent tapi menyentuh service sistem.

### Memasang di mesin lain

Jangan pakai jalur di atas. Ada dua artefak yang sudah membawa dependency-nya:

```bash
php artisan core:bundle          # rakit artefak native untuk OS mesin ini
docker pull git.dlabs.id/dlabs-os/core:latest   # atau jalur container
```

Artefak native unpack → `./install.sh` → jalan, tanpa satu pun langkah build. Detailnya di
[`docs/00-reference/75-rilis-native.md`](docs/00-reference/75-rilis-native.md).

---

## Struktur Kode

```
app/                       # Inti, 0-dependency ke paket (ADR-003). Hanya yang dibutuhkan
                           # setiap node: Licensing/, KeyVault/, Commerce/, Mcp/, Support/
resources/js/kernel/       # Shell desktop Svelte: desktop/ (window manager, dock, dialog),
                           # components/ (pustaka UI @dlabsos/ui), lib/, license/, p2p/
plugins/{Nama}/            # Satu folder per app dock — PHP datar + manifest.json + frontend/
                           # (+ daemon/, config/, Tests/, docs/). Isi folder = isi .zip = isi repo
widgets/{Nama}/            # Idem untuk surface desktop persisten
daemons/                   # HANYA daemon core: drunner/ (runner) dan p2p/ (kernel P2P)
storage/daemons/{slug}/    # Artefak build+runtime daemon — gitignored, per-mesin
deploy/                    # plist launchd + service.sh
```

---

## Catatan Infra

- **Supervisor via Homebrew**, bukan system — `/opt/homebrew/opt/supervisor/bin/supervisorctl`.
  Ia dipakai proses per-project, bukan daemon DLabsOS; daemon dipegang `drunnerd`.
- **Sudoers pre-configured** di `/etc/sudoers.d/server-manager` untuk `sudo -n`.
- **Control plane tak bergantung pada service yang ia kelola** (ADR-004): SQLite + session/cache
  file + queue database, bukan Redis/MariaDB. Panel yang mati bersama service yang sedang
  diperbaiki tak bisa dipakai memperbaikinya.

---

## Dokumentasi Lanjutan

Mulai dari [`docs/README.md`](docs/README.md) — index dokumentasi core, lengkap dengan
urutan bacanya. Keputusan arsitektur platform (dan alternatif yang sudah ditolak) ada di
[`docs/ADR.md`](docs/ADR.md); baca sebelum mengusulkan perubahan arsitektur.

Dokumen milik paket **tidak** ada di `docs/` core: ia tinggal di repo paketnya
(`plugins/{Nama}/docs/`, README paket), bersama register pekerjaan terbukanya. Pekerjaan
terbuka core dan paket bawaan ada di `.dlabs/handovers/pending-work.yml` — lokal mesin ini,
tak berversi.
