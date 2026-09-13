# Runtime Paths

Lokasi file & artefak yang dibaca/ditulis saat app jalan. Penting untuk debugging ("kenapa nginx ga reload?" → cek path sini dulu).

App ini sendiri dilayani **Laravel Octane di atas FrankenPHP** (port 5758, via launchd), bukan `php artisan serve`. Daemon paket (metricsd/aichatd/termd/dcode-agent/dnetadmind) hidup di dalam paketnya, `{paket}/daemon/{slugDaemon}` + `storage/daemons/{slugDaemon}`; daemon core (p2pd, dmigrasid, drunnerd) tetap di `daemons/{slug}`, dijalankan runner `drunnerd` — bukan Supervisor, bukan plist per-daemon. Deklarasi daemon dibaca dari **tiga** lokasi manifest (lihat §Daemon di bawah). Driver internal: `SESSION_DRIVER=file`, `CACHE_STORE=file`, `QUEUE_CONNECTION=database`. Path hardcode mengasumsikan Homebrew Apple Silicon (`/opt/homebrew/`). **Di Windows tak satu pun path itu berlaku**: tak ada launchd, tak ada Octane/FrankenPHP (app dilayani `php artisan serve`), dan tak ada Unix socket — `aichatd` dihubungi lewat loopback TCP (ADR-022). Perbedaan per-daemon dinyatakan di blok `"windows"` manifestnya (ADR-021), bukan di kode.

---

## File yang ditulis app

| Path | Format | Ditulis oleh | Fungsi |
|---|---|---|---|
| `storage/nginx/{domain}.conf` | Nginx conf | `NginxService` | Vhost project, di-include oleh Nginx master |
| `storage/nginx/{domain}.json` | JSON | `NginxService` | Sidecar untuk form editor (parsed view) |
| `storage/supervisor/conf.d/server_manager_project_{id}.conf` | Supervisor program+group | `SupervisorService` | Satu file per project, isi semua proses native project itu (queue, worker, custom) + `[group:server_manager_project_{id}]`, di-include oleh Supervisor master |
| `/opt/homebrew/etc/supervisor.d/{program}.conf` | Supervisor program | Manual (hand-authored) | Conf per-project di luar kendali app — read-only, lihat `is_external` di `ProjectProcess` |
| `/etc/hosts` | hosts(5) | `HostsService` | Entry `127.0.0.1 {domain}` per project |
| `database/database.sqlite` | SQLite | Laravel | State app (lihat [`20-database.md`](20-database.md)) |

Semua aksi tulis ke `/etc/*` lewat `sudo -n` ke perintah yang sudah di-whitelist di `/etc/sudoers.d/server-manager`.

---

## File yang dibaca app

| Path | Sumber | Dibaca oleh | Fungsi |
|---|---|---|---|
| `/opt/homebrew/etc/nginx/nginx.conf` | Nginx | `NginxController@master` | Master config (UI edit) |
| `/opt/homebrew/etc/supervisord.conf` | Supervisor | `SupervisorController` | Setting global supervisor |
| Output `brew services list` | shell | `BrewServicesProbe` + `HealthService` | Status service |
| Output `supervisorctl status` | shell | `SupervisorService` | Status process |
| `http://127.0.0.1:3030/{snapshot,stream,...}` | metricsd | widget `metrics` (`metricsStore.js`, langsung dari browser) | Data CPU/RAM/disk (port dibaca dari `manifest.daemon.port`, bukan hardcode) |
| `http://127.0.0.1:3032/{stream,hosts,ports,interfaces,info}` | dnetadmind | plugin `dnetadmin` (langsung dari browser, SSE) | Pemindaian LAN. Token wajib (`storage/daemons/dnetadmin/token`, dibuat daemon, diserahkan Laravel lewat `/api/plugins/dnetadmin/config`) |
| `http://127.0.0.1:3037/v1/...` (TCP loopback) | aichatd | `AiChatService::sendMessage()` via `Http::` facade | Kirim pesan AI Chat, terima balasan + biaya (port dibaca dari `config('services.aichatd.port')`, sama dengan `manifest.daemon.port`) |

---

## Binary yang dijalankan

| Binary | Path | Dipakai untuk |
|---|---|---|
| `nginx` | `/opt/homebrew/bin/nginx` | Reload, config test |
| `supervisorctl` | `/opt/homebrew/opt/supervisor/bin/supervisorctl` | Control process |
| PHP per-versi | `/opt/homebrew/opt/php@{ver}/bin/php` | Probe versi |
| `redis-cli` | `/opt/homebrew/bin/redis-cli` | Flush, ping |
| `mysql` / `mariadb` | `/opt/homebrew/opt/mariadb/bin/mariadb` | Create/drop DB |
| `psql` | `/opt/homebrew/opt/postgresql@18/bin/psql` | Create/drop DB |
| `brew` | `/opt/homebrew/bin/brew` | Start/stop/restart service |
| `p2pd` | `storage/daemons/p2p/p2pd` (hasil `cargo build --release` oleh `daemon:sync`, gitignored) | Kernel P2P (Rust/iroh) — lihat bagian daemon di bawah |
| `metricsd` | `storage/daemons/metrics/metricsd` (hasil `go build` oleh `daemon:sync`, gitignored per-mesin — binary lama `bin/metricsd` tidak dipakai lagi) | Daemon metrics |
| `dnetadmind` | `storage/daemons/dnetadmin/dnetadmind` (hasil `go build` oleh `daemon:sync`, gitignored) | Pemindai LAN plugin DNetAdmin. Tidak butuh sudo (ICMP lewat socket datagram), tapi **butuh izin "Jaringan Lokal" macOS** untuk membaca nama `.local`. Izin itu melekat pada proses INDUK, jadi yang harus diberi izin adalah `drunnerd`, bukan `dnetadmind` — tanpa izin, IP/MAC/vendor tetap terdeteksi dan daemon melaporkan `mdns_blocked` |
| `arp` / `route` / `networksetup` | `/usr/sbin/arp`, `/sbin/route`, `/usr/sbin/networksetup` | Dibaca `dnetadmind` (argumen array, tanpa shell) untuk tabel ARP, gateway default, dan SSID |
| `arp-guard` | `/usr/local/libexec/dnetadmin/arp-guard` (root:wheel 0755, dipasang `plugins/DNetAdmin/provision.sh` — BUKAN `daemon:sync`) | Helper karantina DNetAdmin: SATU-SATUNYA bagian root (injeksi frame ARP via `/dev/bpf`). Di-spawn `dnetadmind` lewat `sudo -n` HANYA selama mode karantina aktif; di-whitelist NOPASSWD di `/etc/sudoers.d/dnetadmin`. Tanpa provision, fitur karantina no-op (arm gagal bersih) |
| `claude` (resolve sendiri, PATH diperkaya) | dipanggil dari `widgets/AiChat/daemon/ai-chat/config.py`, BUKAN Laravel | Daemon AI Chat — `aichatd` (proses Python terpisah) yang exec `claude` lewat Claude Agent SDK, Laravel tidak lagi exec CLI ini langsung |

---

## Port mapping PHP-FPM

| Versi | Port |
|---|---|
| 7.4 | 9074 |
| 8.0 | 9080 |
| 8.1 | 9081 |
| 8.2 | 9082 |
| 8.3 | 9083 |
| 8.4 | 9084 |
| 8.5 | 9000 |

Convention: `port = 9000 + (minor * 10 + patch_minor)`, dengan 8.5 dapat slot `9000` untuk back-compat default. Detail aktual ada di `PhpService`.

---

## Daemon: `{paket}/daemon/{slugDaemon}` + `storage/daemons/{slugDaemon}`

Daemon adalah milik paket (widget/plugin), bukan proses di root project — tak satu pun dikelola Supervisor di host ini. Konvensi:

- **Source** daemon paket hidup di dalam paketnya, `{paket}/daemon/{slugDaemon}/` (tracked di git, portable, ikut `widget:pack`). Daemon core tanpa pemilik tetap di `daemons/{slug}/`.
- **Artefak build & runtime** (binary, `.venv`, sqlite) di `storage/daemons/{slugDaemon}/` — gitignored, per-mesin.
- Yang menjalankan & mengawasi semuanya: **`drunnerd`** (`daemons/drunner/`, HTTP `127.0.0.1:3034`). Ia memindai manifest sendiri secara berkala, jadi paket yang dipasang menyala tanpa langkah manual dan tanpa artefak perantara — tak ada plist per-daemon. Kontrak unit, batas, dan pembagian kerjanya dengan `daemon:sync`: [`35-process-runner.md`](35-process-runner.md). **Supervisor di mesin host ini tinggal untuk proses per-project DWebEnv.** Di luar `drunnerd`/Supervisor, `App\Support\DaemonManager` sendiri sudah lewat abstraksi `App\Support\Daemon\ServiceManager` (launchd macOS, systemd Linux, Task Scheduler Windows — dipilih via `PHP_OS_FAMILY`) — bukan hardcode `launchctl` lagi. ⚠️ Di image Docker uji, runner belum dipasang, jadi daemon dijalankan Supervisor (`p2pd`, `p2plisten`, `metricsd`, `aichatd`, `termd`, `dcode-agent` di `.deploy/docker/supervisord.conf`).
- Deklarasi daemon (blok `"daemon"` / `"daemons"`) dibaca dari **tiga** lokasi manifest, dan `DaemonManager` men-scan ketiganya: `widgets/{Nama}/manifest.json` (widget), `plugins/{Nama}/manifest.json` (plugin), dan `daemons/{slug}/manifest.json` (**daemon core tanpa paket pemilik**, mis. `p2p` dengan `kind:"core"`). Lihat [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md#daemon-widget-blok-manifest-daemon). Token `{ROOT}`=base_path · `{SOURCE}`=source daemon (diturunkan dari letak manifest, bukan dari slug) · `{RUNTIME}`=`storage/daemons/{slugDaemon}` · `{HOME}` · `{UID}` · `{PORT}` · `{SOCKET}` disubstitusi di `program`, `cwd`, `env`, `build`, `ready`, dan `health`. `"build"` boleh list string polos (semua OS) atau object `{"darwin":[...],"linux":[...],"windows":[...]}` untuk daemon yang command build-nya beda per OS.
- `runtime` yang dipakai sekarang: `go`, `python`, `rust`.

⚠️ **Mengubah source tidak membangun ulang apa pun dengan sendirinya.** Pemindai runner melihat *deklarasi* (manifest), bukan kode; dan `build()` — di Go maupun PHP — melewati build kalau artefak `ready` sudah ada. Sesudah mengubah source Go/Rust/Python, jalankan `php artisan daemon:sync --slug={slug} --force`, lalu `drunnerd restart {slug}`. Tanpa `--force`, output "built" bukan bukti binary-nya baru — verifikasi lewat mtime binary atau curl endpoint.

### p2p (p2pd, Rust) — daemon CORE

| Path | Fungsi |
|---|---|
| `daemons/p2p/src/*.rs` + `Cargo.toml` | Source kernel P2P (iroh + iroh-gossip + Automerge) |
| `daemons/p2p/manifest.json` | Deklarasi daemon **tanpa paket pemilik** (`kind:"core"`) — inilah lokasi manifest ketiga |
| `storage/daemons/p2p/p2pd` | Binary hasil `cargo build --release`, gitignored |
| `storage/daemons/p2p/identity.key` | Kunci identitas node ed25519 (EndpointId diturunkan dari sini) — perms 0600, **jangan disalin antar mesin** |
| `storage/daemons/p2p/enc.key` | Kunci X25519 untuk enkripsi mailbox/doc — perms 0600, **sama rahasianya dengan `identity.key`** |
| `storage/daemons/p2p/config.json` | Ditulis-ulang penuh oleh `P2pService::writeDaemonConfig()` dengan sekumpulan kunci tetap — **jangan menaruh setelan lain di sini, akan terhapus senyap tiap boot**; setelan tambahan lewat ENV di plist |
| `pinned_contacts.json`, `trusted_contacts.json`, `local_names.json`, `liveness.json` | Empat store lokal **non-CRDT**: preferensi & pengamatan sepihak node ini, sengaja tak ikut merge |
| `mailbox_seen.json` | State dedupe `(app,id)` anti-replay pasca-restart — bukan preferensi |
| `contacts.automerge`, `docs/`, `feed/`, `mailbox/`, `incoming/` | Data CRDT & antrean pipa (direktori kontak, doc, feed, titipan, blob masuk) |
| `custody/` | Titipan BYTE milik orang lain (`{custody_id}.bin` ciphertext + `{custody_id}.json` meta bertanda tangan) — lihat [`50-workspace/70-p2p/10-transport-api.md`](50-workspace/70-p2p/10-transport-api.md). Plafonnya 2GB, disetel lewat ENV `P2P_CUSTODY_MAX_BYTES` di plist (**bukan** `config.json`, lihat baris di atas) |
| `storage/logs/drunner/p2p*.log` | stdout/stderr, berotasi oleh runner |

Diakses **dua arah**: browser lewat `ctx.p2p` (SSE + HTTP ke `127.0.0.1:3040`) dan Laravel lewat `P2pService`/`p2p:listen`. Kontrak lengkap: [`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md).

⚠️ **Wajib re-codesign sesudah `--force` rebuild di macOS Apple Silicon.** Langkah build daemon (`daemons/p2p/manifest.json` → `cp target/release/p2pd {RUNTIME}/p2pd`) menimpa binary tanpa menandatanganinya ulang; signature ad-hoc lama jadi invalid, dan proses gagal spawn senyap dengan `last exit reason = OS_REASON_CODESIGNING` (healthz `000`, unitnya berputar restart). Sesudah tiap `daemon:sync --slug=p2p --force`, jalankan `xattr -c storage/daemons/p2p/p2pd && codesign --force -s - storage/daemons/p2p/p2pd` lalu `drunnerd restart p2p`, dan verifikasi `healthz` benar-benar `200` — jangan percaya output "rebuilt+bootstrapped" saja (deploy pertama kadang lolos tanpa re-sign, deploy berikutnya baru kena).

### metrics (metricsd, Go)

| Path | Fungsi |
|---|---|
| `widgets/Metrics/daemon/metrics/{main,collector,store}.go` + `go.mod`/`go.sum` | Source Go |
| `storage/daemons/metrics/metricsd` | Binary hasil `go build`, gitignored. ⚠️ `bin/metricsd` masih tertinggal di mesin ini — bukan binary yang dijalankan runner |
| `storage/daemons/metrics/metrics.sqlite` | Ring buffer persist, gitignored. ⚠️ `storage/metrics.sqlite` masih tertinggal di mesin ini — bukan file yang dibaca |
| `storage/logs/drunner/metrics*.log` | stdout/stderr, berotasi oleh runner |
| `deploy/nginx-metrics.conf` | Template location block untuk proxy `/metrics/` (referensi historis) |

### ai-chat (aichatd, Python)

| Path | Fungsi |
|---|---|
| `widgets/AiChat/daemon/ai-chat/{main,config,session_manager,claude_client,auth}.py` | Source Python |
| `widgets/AiChat/daemon/ai-chat/requirements.txt` | Dependency (fastapi, uvicorn, claude-agent-sdk, python-dotenv) |
| `widgets/AiChat/daemon/ai-chat/.env` | `CLAUDE_CODE_OAUTH_TOKEN` (hasil `claude setup-token`) — **cadangan, bukan sumber utama**; sumber utamanya login macOS lewat Keychain, lihat [Sumber kredensial CLI](#sumber-kredensial-cli-claude) di bawah — TIDAK di `.env` Laravel |
| `storage/daemons/ai-chat/.venv/` | Virtualenv (dibuat `daemon:sync`, gitignored) |
| `storage/daemons/ai-chat/aichatd.sock` | Unix socket — jalur Laravel↔aichatd di POSIX, gitignored. Di Windows jalurnya `127.0.0.1:3036`, tanpa berkas socket sama sekali |
| `storage/logs/drunner/ai-chat*.log` | stdout/stderr, berotasi oleh runner |

### Sumber kredensial CLI `claude`

Sumber utamanya **login Claude di macOS** (item Keychain generic-password `Claude Code-credentials`, hasil `claude login`). Token `CLAUDE_CODE_OAUTH_TOKEN` di `.env` daemon hanya **cadangan** — dan peran cadangan itu ditegakkan oleh daemon, bukan oleh CLI: precedence bawaan CLI menaruh `CLAUDE_CODE_OAUTH_TOKEN` **di atas** login Keychain, jadi token yang menempel di env proses akan merebut peran sumber utama. Karena itu `config.py` mem-**pop** token dari `os.environ` (bukan `get`), dan `auth.py` baru menyuntikkannya per-koneksi lewat `ClaudeAgentOptions.env` setelah percobaan Keychain gagal. Daemon `dcode-agent` memakai `auth.py` yang kembar identik.

`GET /healthz` menyatakan mode yang sedang berlaku: `auth: "keychain"` (normal) vs `auth: "fallback_token"` (Keychain tak terbaca, daemon bertahan pakai token `.env`), plus `fallback_token_configured` untuk tahu apakah cadangan itu ada. Peralihan ke cadangan juga menulis satu baris `WARNING` ke `storage/logs/drunner/ai-chat-error.log`.

**Syarat yang mudah terlewat: proses daemon wajib punya `USER` di environment.** CLI mencari kredensialnya lewat `security find-generic-password -a <account> -s <service>`, dan `<account>` diambil dari identitas user proses. `drunnerd` membangun env anak **dari nol** (`supervise/process_unix.go`, tanpa `os.environ`), jadi `USER` memang absen kecuali dideklarasikan — dan CLI yang tak menemukan item itu melapor `Not logged in · Please run /login` meski login macOS-nya sehat. `auth.py` karena itu selalu menyuntikkan `USER` (dan `HOME` kalau kosong) ke env subprocess CLI.

Terukur di mesin ini, `claude -p` dengan env bersih:

| env | hasil |
|---|---|
| `HOME` saja | `Not logged in · Please run /login` |
| `USER` saja | sukses |
| `HOME` + `USER` | sukses |

**Mode kegagalan: `Not logged in · Please run /login` padahal login macOS aktif.** Artinya CLI gagal **menemukan/membaca** kredensial, bukan kredensialnya ditolak — penandanya `duration_api_ms: 0`, API tak pernah dipanggil. Periksa `USER` di env proses daemon lebih dulu (`ps -Eww -p <pid>`); itu penyebab yang sudah pernah terjadi. Sesi Claude Code interaktif yang sedang berjalan tetap normal karena kredensialnya sudah di memori — jadi "sesi saya masih jalan" bukan bukti daemon bisa login.

Yang **bukan** penyebab, supaya tidak salah kejar: blok `access:` item Keychain yang hanya menyebut `/usr/bin/security` itu **normal**, bukan ACL rusak — CLI memang membaca dan menulis item ini dengan memanggil `security` sebagai subprocess, jadi itulah aplikasi yang tercatat di ACL-nya. `claude login` ulang, bahkan menghapus item lalu login lagi, tidak mengubah apa pun kalau `USER`-nya yang hilang.

Diakses HANYA dari Laravel (`AiChatService::sendMessage()`, lewat `App\Support\AichatdTransport` yang memilih Unix socket atau loopback TCP dari config — lihat ADR-022) — **tidak pernah langsung dari browser**, beda dari `metricsd`. Default `AICHATD_SOCKET` di `config/services.php` = `storage_path('widgets/AiChat/daemon/ai-chat/aichatd.sock')`. Detail kontrak endpoint: `widgets/AiChat/daemon/ai-chat/README.md`.

---

## Lokasi launchd (server.test sendiri)

App ini sendiri (`server.test`) tidak lagi lewat nginx/PHP-FPM — dilayani **Laravel Octane di atas FrankenPHP** (`php artisan octane:start --server=frankenphp --host=127.0.0.1 --port=5758 --admin-port=2019 --workers=4 --max-requests=500`), dikelola launchd (LaunchAgent, bukan LaunchDaemon/root, supaya ownership file `storage/`/`database.sqlite` tetap user biasa). Bukan lagi `php artisan serve` (dev server bawaan PHP) — lihat catatan fork() di bawah untuk konsekuensi historis pergantian ini. Ada **lima** template LaunchAgent di `deploy/launchd/` — app, queue, reverb, `p2p-listen`, dan runner (`drunnerd`). ⚠️ `deploy/service.sh` cuma mengelola **tiga** yang pertama (lihat `LABELS` di dalamnya); plist `p2p-listen` dan plist runner di luar loop itu, jadi jangan berasumsi `service.sh restart` menyentuhnya:

| Path | Fungsi |
|---|---|
| `deploy/launchd/com.dlabs.server-test.plist` | Template plist HTTP server (in-repo) |
| `deploy/caddy/Caddyfile` | Config Caddy/FrankenPHP in-repo (dipakai lewat `--caddyfile=` di plist). Salinan stub Octane + `bind {$OCTANE_BIND_HOST:127.0.0.1}` — **di sinilah alamat listen sebenarnya ditentukan**: `--host` diabaikan Octane untuk frankenphp, jadi tanpa file ini Caddy bind ke semua interface. Buka ke jaringan (uji lintas-mesin) dengan `OCTANE_BIND_HOST=0.0.0.0` di plist + restart |
| `deploy/launchd/com.dlabs.server-test-queue.plist` | Template plist queue worker — **wajib untuk `RebuildAssetsJob`** (`plugins/DSystem/Jobs/`), lihat catatan di bawah |
| `deploy/launchd/com.dlabs.server-test-p2p-listen.plist` | Template plist `p2p:listen` — proses permanen penyerap event SSE dari `p2pd` (identitas, feed lisensi/katalog, mailbox order). **Tak ikut `deploy/service.sh`** |
| `deploy/launchd/com.dlabs.server-test-reverb.plist` | Template plist `reverb:start` — WebSocket broadcast (Laravel Reverb), dipakai sinkronisasi realtime window layout antar tab/desktop (`window-layout` channel, lihat [`50-workspace/00-desktop-kernel.md`](50-workspace/00-desktop-kernel.md)). Port `REVERB_PORT` di `.env` (localhost-only, tidak diekspos keluar) |
| `deploy/launchd/com.dlabs.server-test.runner.plist` | Template plist `drunnerd` — runner proses yang menjalankan SEMUA daemon paket. **Tak ikut `deploy/service.sh`**. Menghentikannya menghentikan ketujuh daemon di bawahnya |
| `~/Library/LaunchAgents/com.dlabs.server-test*.plist` | Working copy (dipasang `deploy/service.sh install`) |
| `deploy/service.sh` | Wrapper `launchctl` — `install\|uninstall\|start\|stop\|restart\|status`, loop atas semua Label |
| `storage/logs/launchd-server-test*.log` | stdout/stderr masing-masing service |

> Plist di folder ini adalah plist **app** — sisi Laravel (Octane, `queue:work`, Reverb, `p2p:listen`) plus plist runner. Daemon paket **tidak** punya plist: `drunnerd` yang menjalankannya, dan ia menemukannya dari manifest. Lihat [bagian Daemon](#daemon-daemonsslug--storagedaemonsslug) di atas.
>
> `DaemonManager::renderPlist()` masih ada dan masih dipakai — di mesin yang tak punya runner (instalasi baru, CI, image Docker), plist per-daemon itulah yang menjalankannya.

Port 80 sudah tidak dipakai oleh `server.test` (vhost lama dipindah ke `/opt/homebrew/etc/nginx/servers-disabled/server.test.conf`, bukan dihapus, untuk rollback instan). **Penting**: `nginx.conf` pakai `include servers/*;` tanpa filter ekstensi — vhost nonaktif harus dipindah ke luar folder `servers/` sepenuhnya (bukan cukup di-rename `.disabled` di tempat), kalau tidak nginx tetap membacanya dan menimbulkan "conflicting server name".

### Kenapa ada queue worker terpisah (`com.dlabs.server-test-queue`)

**Sejak migrasi AI Chat ke daemon `aichatd` (lihat di atas), queue worker ini TIDAK lagi dipakai fitur AI chat** — sekarang dipakai `RebuildAssetsJob` (`plugins/DSystem/Jobs/`). Bagian di bawah ini dipertahankan sebagai catatan historis/preseden: kalau nanti ada fitur lain yang exec CLI eksternal yang butuh akses Keychain/XPC, masalah dan fix yang sama kemungkinan berlaku.

**Bukti kedua (2026-07-21, daemon `dcode-agent`):** daemon task-queue coding agent DCode
(`plugins/DCode/daemon/dcode-agent/`, lihat [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md)) jalan
sama seperti `aichatd`, dengan `CLAUDE_CODE_OAUTH_TOKEN` **kosong** di `.env`-nya.
Diverifikasi lewat 2 task percobaan nyata (`GET runnable-tasks` → `POST claim` → turn
`ClaudeSDKClient` sungguhan → `POST complete`, status `done`) — tanpa isi token sama sekali,
mengonfirmasi fallback Keychain berlaku untuk proses launchd APAPUN yang exec CLI `claude`, bukan
cuma `aichatd` secara spesifik.

**Catatan historis (regime lama `php artisan serve`, sebelum pindah ke Octane FrankenPHP).** `php artisan serve` pakai dev server bawaan PHP yang **fork() per request** untuk menangani koneksi. Proses hasil fork() itu kehilangan koneksi Mach/XPC ke `securityd`, sehingga kalau ada kode yang exec CLI eksternal (mis. `claude`) langsung dari request handler, akses Keychain selalu gagal dengan "Not logged in · Please run /login" — **meski CLI-nya sendiri login normal dan dijalankan manual dari Terminal berhasil**. Ini sudah dibuktikan lewat beberapa eksperimen launchd terisolasi (Python vs PHP, proc_open bertingkat, `launchctl asuser`) — bukan soal bahasa/auth method, murni karakteristik fork() dev server. Fix generiknya: proses yang exec CLI Keychain-sensitive **wajib** dipanggil dari proses yang tidak fork — mis. `php artisan queue:work database` (persistent, single-process, di-spawn fresh oleh launchd) atau daemon independen (pola `aichatd`, lihat di atas — dijalankan `drunnerd`, yang sendirinya di-spawn langsung oleh launchd; Supervisor juga terbukti bisa exec `claude` dengan akses Keychain normal).

Perlu dicatat: produksi app ini pakai driver `queue: database` (bukan `redis`, sesuai prinsip "control-plane tidak boleh bergantung pada service yang ia kelola" — lihat [`00-architecture.md`](00-architecture.md)).

---

## Sudoers

`/etc/sudoers.d/server-manager` — di-create oleh `install.sh`. Whitelist perintah yang boleh dijalankan `sudo -n` (non-interactive) dari Laravel:

- Reload Nginx (`nginx -s reload`, `nginx -t`)
- Edit `/etc/hosts` (script wrapper)
- Restart PHP-FPM (`brew services restart php@{ver}`)

Tanpa file ini, semua aksi tulis ke sistem akan minta password → UI gagal.

---

## Catatan path Intel Mac

Kalau ada user Intel Mac, semua `/opt/homebrew/` jadi `/usr/local/`. Saat ini app hardcode ke Apple Silicon path; adaptasi belum ada.
