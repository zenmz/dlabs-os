# Konteks Sesi: DLabsOS (server.test)

> Dokumen ini untuk memberikan konteks operasional ke sesi Claude baru yang **tidak tercakup** di `00-reference/` (env config, sudoers, catatan histori setup) — supaya tidak perlu eksplorasi ulang dari awal.
>
> Untuk struktur folder, skema DB, konvensi naming, feature map, arsitektur → itu semua sudah dicatat di `00-reference/` (lihat [`../README.md`](../README.md) sebagai index). **Jangan diduplikasi di sini** — dokumen ini fokus ke hal yang belum ada tempatnya di `00-reference/`.

---

## Tentang Proyek

**Nama**: DLabsOS — dulu "Server Manager Dashboard", kini personal workspace/desktop (lihat [`../00-reference/50-workspace/README.md`](../00-reference/50-workspace/README.md))
**Lokasi Repo**: `/Users/dlabs/projects/server.test`
**User mesin**: `dlabs` · **Platform target**: macOS + Homebrew (`/opt/homebrew`)

Ringkasan komponen & stack lengkap → [`../00-reference/00-architecture.md`](../00-reference/00-architecture.md). Path binary, port PHP-FPM, sudoers whitelist → [`../00-reference/30-runtime-paths.md`](../00-reference/30-runtime-paths.md).

---

## Konfigurasi `.env` — koneksi ke database project yang dikelola

Ini **tidak** sama dengan DB internal app (SQLite, lihat [`../00-reference/20-database.md`](../00-reference/20-database.md)). Baris ini di `.env` dipakai `DatabaseService` untuk connect ke server MariaDB/PostgreSQL yang mengelola database milik tiap project:

```
DB_CONNECTION=sqlite

PROJECT_MYSQL_HOST=127.0.0.1
PROJECT_MYSQL_PORT=3306
PROJECT_MYSQL_USERNAME=root
PROJECT_MYSQL_SOCKET=/tmp/mysql.sock

PROJECT_PGSQL_HOST=127.0.0.1
PROJECT_PGSQL_PORT=5432
PROJECT_PGSQL_USERNAME=dlabs
```

---

## Supervisor — log path

Selain lokasi conf (lihat [`runtime-paths.md`](../00-reference/30-runtime-paths.md)), log process ditulis ke:

```
storage/logs/supervisor/{program_name}.{out|err}.log
```

Naming program: `server_manager_project_{project_id}_{process_name}`. Command di-wrap `/bin/zsh -lc '{command}'`.

---

## Pemulihan: supervisord wedged & Octane tak mau naik

Dua kegagalan yang saling menyambung dan sama-sama menumbangkan panel `:5758`. Nginx dan website yang dilayaninya **tidak** terpengaruh — itu proses lain.

**1. supervisord wedged** (socket ada tapi tak merespons, `supervisorctl` menggantung). Ini rantai sebabnya: `DashboardController::servicesStatus` memanggil supervisor untuk `process_summary`, jadi setiap request status ikut menggantung sampai `Process::timeout` (~5 detik). Dengan empat worker Octane, panel tersaturasi dan berhenti menjawab.

```bash
pkill -9 -f supervisor/bin/supervisord
rm -f /opt/homebrew/var/run/supervisor.sock
brew services start supervisor
supervisorctl -c /opt/homebrew/etc/supervisord.conf status   # harus menjawab
```

**2. Octane crash-loop "Port already in use".** Hampir selalu **frankenphp orphan** (ppid 1) yang masih menahan port 2019/5758 — bukan masalah env atau kode.

```bash
pkill -9 -f frankenphp
lsof -iTCP:5758 -iTCP:2019 -sTCP:LISTEN     # harus kosong
launchctl kickstart -k gui/$(id -u)/com.dlabs.server-test
```

Pencegahannya: jangan restart Supervisor (atau MariaDB/PostgreSQL) di mesin ini saat jam produktif. Untuk memvalidasi aksi service, pakai yang reversibel dan ringan — `redis start/stop`, `nginx reload`.

---

## Riwayat setup (bin/install.sh)

`bin/install.sh` dibuat 2026-06-11 untuk setup idempotent macOS + Linux (10 step: preflight → install packages → configure PHP-FPM/Nginx/MariaDB/PostgreSQL/Supervisor → setup Laravel → `/etc/hosts` → summary). Detail langkah ada di file `bin/install.sh` itu sendiri (source of truth, jangan diduplikasi di sini) — baca komentar di dalamnya kalau butuh detail step.

**2026-07-14**: `server.test` (app ini sendiri) dilepas dari nginx — sekarang dilayani `php artisan serve --port=5758` via launchd (STEP 9.5 di `bin/install.sh`, hanya jalan di macOS). Nginx **tetap** di-install/dikonfigurasi (STEP 4) karena masih dipakai untuk vhost project lain yang dikelola app ini. Lihat [`../00-reference/30-runtime-paths.md#lokasi-launchd-servertest-sendiri`](../00-reference/30-runtime-paths.md) untuk detail path, dan `deploy/service.sh` untuk lifecycle management (setara `systemctl`). `Dockerfile.test`/`docker-compose.test.yml` (sandbox Linuxbrew untuk uji `bin/install.sh`) sudah dihapus dari repo. `install.sh` dipindah ke `bin/install.sh` (2026-07-14).

**2026-07-16**: control-plane dilepas dari ketergantungan Redis. `.env` produksi diubah `SESSION_DRIVER=file`, `CACHE_STORE=file`, `QUEUE_CONNECTION=database` (sebelumnya semua `redis`) supaya mematikan Redis lewat dashboard tidak menumbangkan app-nya sendiri (prinsip di [`../00-reference/00-architecture.md`](../00-reference/00-architecture.md)). Plist queue (`com.dlabs.server-test-queue`) diubah `queue:work redis` → `queue:work database` (tabel `jobs` SQLite sudah ada). Plist server ditambah `--no-reload` + env `PHP_CLI_SERVER_WORKERS=4` → built-in server sekarang fork 4 worker paralel (tanpa `--no-reload`, Laravel abaikan var itu & jatuh ke 1 worker serial — akar freeze di insiden `20260716-06`). Kedua plist repo (`deploy/launchd/`) + working copy (`~/Library/LaunchAgents/`) sudah disamakan & di-reload via `launchctl bootout`+`bootstrap`.

**2026-07-16 (lanjut)**: serving `server.test` diganti dari `php artisan serve` ke **FrankenPHP + Laravel Octane** (Fase 1b, port 5758 tetap). Plist `ProgramArguments`: `octane:start --server=frankenphp --host=127.0.0.1 --port=5758 --admin-port=2019 --workers=4 --max-requests=500` (env `PHP_CLI_SERVER_WORKERS` dibuang). `--admin-port` **wajib** untuk port <8000 (FrankenPHP hitung admin Caddy = `2019 + (port-8000)` → negatif tanpa override). Binary `./frankenphp` (162M, PHP 8.5 ZTS + Caddy) di-unduh `php artisan octane:install --server=frankenphp`, **gitignored** — re-download saat setup ulang mesin. Worker mode = Laravel boot sekali, warm ~2.5ms. Rollback: `~/Library/LaunchAgents/com.dlabs.server-test.plist.bak-artisanserve` → copy balik + reload. Queue plist tak berubah. metricsd tetap daemon independen (tak diserap). Detail: [`../00-reference/00-architecture.md`](../00-reference/00-architecture.md).

---

## Catatan Penting

- **Mesin ini sudah production** — jangan run `bin/install.sh` di mesin ini langsung tanpa review dulu.
- `bin/install.sh` idempotent: aman dirun ulang, skip kalau sudah terkonfigurasi. `www.conf` di-backup ke `www.conf.bak` sebelum dipatch (sekali saja).
- Sejak 2026-07-15, conf Supervisor native (dikelola `SupervisorService::sync()`) ditulis ke `storage/supervisor/conf.d/` (mirror pola `storage/nginx/`), **bukan** lagi langsung ke `/opt/homebrew/etc/supervisor.d/`. `/opt/homebrew/etc/supervisor.d/` tetap dipakai, tapi khusus conf hand-authored per-project (read-only dari sisi app, lihat `is_external` di `ProjectProcess`). `supervisord.conf` meng-include KEDUA folder sekaligus.
- Cara jalankan dev server sehari-hari → lihat Quick Start di [`../../README.md`](../../README.md) root repo (satu-satunya tempat command itu didokumentasikan).
