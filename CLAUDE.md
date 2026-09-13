# CLAUDE.md

Panduan untuk Claude Code di repo ini (`dlabs-os/core`).

## Baca dulu

1. [`docs/README.md`](docs/README.md) — index dokumentasi core.
2. [`docs/ADR.md`](docs/ADR.md) — keputusan platform yang masih berlaku + alternatif yang **sudah ditolak**. Wajib sebelum mengusulkan perubahan arsitektur.
3. Kalau tugasmu menyentuh satu paket: `plugins/{Nama}/docs/` (dokumen + `pending-work.yml` paket itu) dan README/CLAUDE.md paketnya.
4. Pekerjaan terbuka core & paket bawaan: `.dlabs/handovers/pending-work.yml` (lokal mesin, tak berversi).

## Aturan repo

- **Single-user, localhost, macOS.** Jangan tambahkan auth/RBAC/multi-tenancy (ADR-001).
- **Mesin ini produksi.** Jangan jalankan `bin/install.sh` atau restart Supervisor tanpa review (ADR-002, `docs/30-sessions/10-session-context.md`).
- **Satu UI: workspace Svelte di `/`** (island architecture). Tidak ada Blade/Alpine.
- **Kode domain milik paketnya, bukan `app/`.** Inti 0-dependency ke plugin/widget — pakai interface, event, atau registry (ADR-003/016). Plugin di `plugins/{Nama}/`, widget di `widgets/{Nama}/`, daemon di `{paket}/daemon/{slug}/`.
- **Tiap paket custom punya repo sendiri** (ADR-013); folder di sini **adalah** clone-nya, dan nama folder wajib sama dengan nama repo (PSR-4). Paket bawaan (`"protected": true`) menyatu di core.
- **Pengetahuan ikut domainnya** (ADR-047): dokumen & register paket di repo paketnya; `docs/` core hanya platform.
- **Rust `daemons/p2p/` = kernel, bukan domain logic.** Jangan tambah semantik plugin ke Rust; pakai `ctx.p2p.mailbox`. Pekerjaan P2P + Worker presence dikerjakan otonom tanpa konfirmasi tiap langkah.
- **Lingkup test mengikuti yang disentuh** (ADR-039): inti → `composer test:core`; satu paket → `php artisan test plugins/{Nama}/Tests`. `composer test` menyeluruh hanya kalau diminta.
- **Build image tak pernah menjalankan test** (ADR-038).
- **Kode core jalan di macOS, Linux, DAN Windows.** Jangan panggil perkakas POSIX lewat shell: `command -v` → `App\Support\BinaryFinder`; `exec('rm -rf …')` → `hapusFolderTes()`; `exec("cd $dir && …")` → `jalankanDiFolder()` (keduanya di `tests/Pest.php` — `cd` tanpa `/d` di cmd.exe tak pindah drive, dan itu sempat melahirkan commit liar di repo core). Pisahkan PATH dengan `PATH_SEPARATOR`, bukan `:`. Dijaga `tests/Feature/CrossOsConventionTest.php`; jangkauannya core saja — test paket tinggal di repo paketnya.
- **String user-facing baru wajib lewat `t()`/`ctx.t()`** (`docs/00-reference/50-workspace/90-i18n.md`).
- **Verifikasi browser boleh untuk fungsi UI, bukan rasa visual** (ADR-010): navigasi, state, form, data, error console boleh diuji sendiri; komposisi/spasi/warna/timing animasi dinilai user. Bersihkan tab yang kamu buka.
- **Keputusan arsitektur dicatat**: platform → `docs/ADR.md`; milik paket → README/`docs/` paketnya. Dokumen `00-reference/` yang relevan diperbarui di commit yang sama.
- **Handover on-demand**, hanya kalau kerja perlu diteruskan; satu sesi satu file baru di `.dlabs/handovers/`, tak pernah menimpa yang lama (ADR-008).

## Konvensi bahasa & komentar

- Nama file kode dan identifier **bahasa Inggris**; dokumentasi **bahasa Indonesia** (ADR-007). Pengecualian existing: `plugins/DMigrasi/daemon/dmigrasi/` (utang, bukan aturan — kode baru di sana tetap Inggris).
- Komentar: default **tidak ada**; hanya WHY non-obvious, **satu baris**. Dilarang naratif-histori dan dilarang mengklaim invariant tanpa kode yang menegakkannya (ADR-006, dijaga `tests/Feature/CommentConventionTest.php`). Pengecualian: `plugins/DMigrasi/daemon/dmigrasi/` — baca `CLAUDE.md`-nya dulu.

## Perintah

```bash
composer run dev       # serve + queue + pail + vite
composer test:core     # testsuite Core (OS saja)
composer test:packages # testsuite Packages
php artisan test plugins/{Nama}/Tests   # satu paket
vendor/bin/pint        # code style
npm run build          # build frontend; wajib bersih setelah ubah Svelte/CSS
php artisan plugin:pack|plugin:install|plugin:uninstall {arg}
php artisan widget:pack|widget:install|widget:uninstall {arg}
php artisan daemon:sync                 # build artefak daemon + reload runner
php artisan core:bundle                 # rakit artefak rilis native
php artisan runner:install              # daftarkan drunnerd ke launchd/systemd/Task Scheduler
```

Test: Pest 4, SQLite in-memory (`phpunit.xml`). Pint preset default Laravel.

## Arsitektur singkat

Laravel = control plane single-user (SQLite, tanpa auth aktif). Workspace Svelte di `/`
memuat plugin lewat `pluginLoader.js` dan widget lewat `widgetLoader.js` — kernel tak
pernah hard-import fitur konkret. Daemon milik paketnya dan dijalankan `drunnerd`;
Supervisor tetap untuk proses per-project DWebEnv. Yang tinggal di inti hanya yang
dibutuhkan setiap node: gerbang lisensi (`app/Licensing/`), kustodi kunci
(`app/KeyVault/`), substrat order (`app/Commerce/`), dan `app/Mcp/`.
Detail: [`docs/00-reference/`](docs/00-reference/README.md) dan
[`docs/00-reference/50-workspace/README.md`](docs/00-reference/50-workspace/README.md).
