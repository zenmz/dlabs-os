# Konteks Sesi: DLabsOS (server.test)

> Konteks operasional mesin ini yang **tidak tercakup** di `00-reference/` — konfigurasi `.env`
> untuk DB project yang dikelola, lokasi log Supervisor, dan playbook pemulihan.
>
> Struktur folder, skema DB, konvensi naming, feature map, dan arsitektur ada di `00-reference/`
> (lihat [`../README.md`](../README.md) sebagai index). **Jangan diduplikasi di sini.**

---

## Tentang Proyek

**Nama**: DLabsOS — personal workspace/desktop (lihat [`../00-reference/50-workspace/README.md`](../00-reference/50-workspace/README.md))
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

## Setup mesin (`bin/install.sh`)

`bin/install.sh` melakukan setup idempotent macOS + Linux dalam 10 step: preflight → install
packages → configure PHP-FPM/Nginx/MariaDB/PostgreSQL/Supervisor → setup Laravel → `/etc/hosts`
→ summary. Detail langkahnya ada di berkas itu sendiri (source of truth, jangan diduplikasi
di sini) — baca komentar di dalamnya kalau butuh detail per step.

`server.test` (app ini sendiri) **tidak** dilayani nginx; ia dilayani Octane/FrankenPHP lewat
launchd (STEP 9.5, hanya jalan di macOS). Nginx tetap di-install/dikonfigurasi (STEP 4) karena
dipakai untuk vhost project lain yang dikelola app ini. Path & plist selengkapnya di
[`../00-reference/30-runtime-paths.md`](../00-reference/30-runtime-paths.md); lifecycle
(setara `systemctl`) lewat `deploy/service.sh`.

Control-plane sengaja **tidak bergantung pada service yang ia kelola**: `.env` produksi memakai
`SESSION_DRIVER=file`, `CACHE_STORE=file`, `QUEUE_CONNECTION=database`, supaya mematikan Redis
dari panel tidak menumbangkan app-nya sendiri (prinsip di
[`../00-reference/00-architecture.md`](../00-reference/00-architecture.md)).

---

## Catatan Penting

- **Mesin ini sudah production** — jangan run `bin/install.sh` di mesin ini langsung tanpa review dulu.
- `bin/install.sh` idempotent: aman dirun ulang, skip kalau sudah terkonfigurasi. `www.conf` di-backup ke `www.conf.bak` sebelum dipatch (sekali saja).
- Conf Supervisor native (dikelola `SupervisorService::sync()`) ditulis ke `storage/supervisor/conf.d/` (mirror pola `storage/nginx/`), **bukan** langsung ke `/opt/homebrew/etc/supervisor.d/`. `/opt/homebrew/etc/supervisor.d/` tetap dipakai, tapi khusus conf hand-authored per-project (read-only dari sisi app, lihat `is_external` di `ProjectProcess`). `supervisord.conf` meng-include KEDUA folder sekaligus.
- Cara jalankan dev server sehari-hari → lihat Quick Start di [`../../README.md`](../../README.md) root repo (satu-satunya tempat command itu didokumentasikan).
