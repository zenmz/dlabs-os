# Arsitektur

Overview komponen + alur request. Untuk struktur folder rinci lihat [`10-structure.md`](10-structure.md), untuk schema DB lihat [`20-database.md`](20-database.md).

---

## Komponen

| Komponen | Bentuk | Tugas |
|---|---|---|
| **Web app** | Laravel 13.8 (PHP 8.3+) | UI + API control plane, semua orkestrasi sistem |
| **DB internal** | SQLite (`database/database.sqlite`) | State app: projects, processes, settings, subdomains |
| **Frontend** | Svelte + Tailwind 4 + Vite (desktop `/`), island architecture | Personal workspace desktop di browser; plugin per-app (lihat [`50-workspace/README.md`](50-workspace/README.md)). Admin Blade+Alpine lama sudah dihapus. |
| **Metrics daemon** | Go binary (source `widgets/Metrics/daemon/metrics/`, binary `storage/daemons/metrics/metricsd`), milik widget `metrics` | Sampling CPU/RAM/disk + SQLite ring buffer + SSE stream. Dijalankan `drunnerd` (bukan Supervisor, bukan launchd) |
| **AI chat daemon** | Python persisten (FastAPI+uvicorn, source `widgets/AiChat/daemon/ai-chat/`), milik widget `ai-chat` | Sesi `ClaudeSDKClient` (Claude Agent SDK) per percakapan AI Chat — diakses lewat Unix socket `storage/daemons/ai-chat/aichatd.sock` **dari Laravel saja** (beda dari metricsd, tidak pernah langsung dari browser). Dijalankan `drunnerd` |
| **Kernel P2P** | Rust binary `p2pd` (source `daemons/p2p/`, di atas iroh + iroh-gossip + Automerge), **milik core** (`manifest.json` `kind:"core"`, bukan milik widget/plugin) | Fabric komunikasi antar-node: empat pipa generik (mailbox 1:1, topic pubsub, doc CRDT, feed append-only) + direktori kontak. **Buta domain** — semantik DChat/DMarket/DWallet 100% di plugin. HTTP lokal `127.0.0.1:3040`, dijalankan `drunnerd` (lihat [`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md)) |
| **WebSocket broadcast** | Laravel Reverb (LaunchAgent terpisah) | Sinkron realtime antar tab (layout window, perubahan entitlement/order) — localhost saja |
| **Reverse proxy** | Nginx (Homebrew) | Vhost per-project (bukan untuk app ini sendiri — lihat `server.test` di bawah) |
| **Server.test sendiri** | **FrankenPHP** (Go + PHP embedded, worker mode via Laravel Octane) via launchd | Melayani app ini di `http://localhost:5758`; dikelola `deploy/service.sh` |
| **Runner proses** | `drunnerd` (Go, source `daemons/drunner/`, `kind:"core"`) | Menjalankan & mengawasi SEMUA daemon paket, ditemukan sendiri dari manifest. HTTP + SSE `127.0.0.1:3034`. Satu-satunya di lapisan ini yang dijalankan launchd langsung. Lihat [`35-process-runner.md`](35-process-runner.md) |
| **Process supervisor** | Supervisor (Homebrew) | **Di mesin host ini**: hanya process per-project DWebEnv; daemon DLabsOS dijalankan `drunnerd`. **Di image Docker uji** ceritanya berbeda: `DaemonManager` hardcoded ke `launchctl`, jadi daemon di sana dijalankan Supervisor (`.deploy/docker/supervisord.conf`) |
| **Database servers** | MariaDB + PostgreSQL (Homebrew) | DB per-project |
| **Cache** | Redis (Homebrew) | Per-project, opsional, prefix-isolated |
| **PHP-FPM** | Multi versi 7.4–8.5 (Homebrew) | 1 instance per versi, port berbeda |

---

## Flow Request

```mermaid
flowchart LR
    U[Browser] -->|http://localhost:5758| PA[FrankenPHP + Octane, launchd]
    PA --> L[Laravel]
    L -->|read/write| S[(SQLite)]
    L -->|shell exec| BREW[brew services]
    L -->|shell exec| SUP[supervisorctl]
    L -->|file write| NGCONF[storage/nginx/*]
    L -->|file write| HOSTS[/etc/hosts]
    U -.->|SSE direct, CORS| MD[metricsd]
    MD -->|sample| SYS[CPU/RAM/disk]
    MD -->|persist| MDB[(metricsd SQLite)]
    L -->|HTTP probe| MD
    L -->|Unix socket| AICHATD[aichatd]
    AICHATD -->|ClaudeSDKClient| CLAUDE[claude CLI]
    U -.->|ctx.p2p, SSE| P2PD[p2pd kernel P2P]
    L -->|P2pService, HTTP| P2PD
    P2PD <-->|iroh QUIC| PEER[Node DLabsOS lain]

    U2[Browser] -->|http://{project}.test| N[Nginx]
    N -->|fastcgi| F[PHP-FPM]
    F --> PJ[App project lain]
```

Inti: **Laravel = control plane**. Semua aksi (provision project, reload nginx, manage process) lewat shell call ke tool Homebrew, plus tulis file config ke lokasi standar. Daemon custom hidup di dalam paket pemiliknya (`{paket}/daemon/{slugDaemon}/`) atau — untuk daemon core tanpa pemilik — di `daemons/{slug}/`, dan dijalankan `drunnerd` (bukan Supervisor), dengan **tiga pola akses berbeda** yang sengaja tidak diseragamkan:

| Pola | Contoh | Kenapa begitu |
|---|---|---|
| Browser ↔ daemon langsung | `metricsd` (SSE) | Stream frekuensi tinggi; melewati Laravel cuma menambah hop |
| Laravel ↔ daemon (Unix socket) | `aichatd` | Butuh kredensial & orkestrasi sesi — jangan pernah diekspos ke browser |
| Keduanya, via SDK | `p2pd` | Kernel P2P: frontend pakai `ctx.p2p`, backend pakai `P2pService` — dua konsumen sah atas fabric yang sama |

Daftar daemon terpasang = scan blok `"daemon"` di `widgets/*/manifest.json`, `plugins/*/manifest.json`, **dan** `daemons/*/manifest.json` (daemon core tanpa paket pemilik) — docs tak mengenumerasinya. App ini sendiri (`server.test`) tidak lagi lewat nginx — nginx yang dikelola tetap dipakai untuk vhost project lain.

**Prinsip: control-plane tidak boleh bergantung pada service yang ia kelola.** App ini mengelola Redis/MariaDB/PostgreSQL/PHP-FPM/Nginx, jadi runtime-nya sendiri sengaja tidak memakai satu pun dari mereka — kalau tidak, mematikan Redis lewat dashboard bisa menumbangkan dashboard-nya sendiri. Karena itu: **web serving** lewat **FrankenPHP** (Go + interpreter PHP embedded, worker mode via Laravel Octane — bukan Nginx/PHP-FPM eksternal; **core tetap Laravel**, nol rewrite), **DB** SQLite (bukan MariaDB/PostgreSQL), **session + cache** driver `file`, **queue** driver `database` (SQLite). Driver-driver ini di-hardcode di `.env` produksi; jangan kembalikan ke `redis`. Fitur Redis browser di dashboard tetap connect ke Redis yang dikelola — itu target yang dikelola, bukan dependency internal, jadi beda urusan.

**Web serving = FrankenPHP.** Satu binary Go (`./frankenphp`, PHP 8.5 ZTS + Caddy, di-unduh `php artisan octane:install --server=frankenphp`, **gitignored** — bukan source, re-download saat setup ulang). launchd menjalankan `php artisan octane:start --server=frankenphp --port=5758 --admin-port=2019 --workers=4 --max-requests=500`. Worker mode = Laravel boot sekali & tahan di memori (respons warm ~2.5ms, bukan cold-boot per request seperti `artisan serve`). Aman karena codebase worker-safe: nol singleton/scoped/static-mutable/SSE-Laravel. metricsd **tidak** diserap — tetap daemon independen dengan siklus hidup terpisah.

**Alamat listen dikunci lewat Caddyfile sendiri, bukan `--host`.** `octane:start --host=127.0.0.1` **tidak berpengaruh** untuk server frankenphp: Octane menyusun alamat site-nya sendiri sebagai `"http://:$port"` tanpa host (`StartFrankenPhpCommand::handle()`), sehingga Caddy bind ke SEMUA interface — workspace ini (terminal PTY, file explorer, aksi git) sebenarnya terbuka di LAN, dan yang menahannya cuma Application Firewall macOS. Karena itu plist memakai `--caddyfile=deploy/caddy/Caddyfile`, salinan stub Octane + directive `bind {$OCTANE_BIND_HOST:127.0.0.1}`. `bind` mengubah alamat listener tanpa menyentuh host matching, jadi `http://server.test:5758` tetap dilayani (beda dari mengganti site address jadi `http://127.0.0.1:5758`, yang justru menolak Host `server.test`). Untuk uji lintas-mesin: set `OCTANE_BIND_HOST=0.0.0.0` di blok `EnvironmentVariables` plist lalu `deploy/service.sh restart`, dan kembalikan sesudahnya. Karena Caddyfile-nya salinan, rekonsiliasi isinya tiap `laravel/octane` di-upgrade.

---

## Layer di dalam Laravel

**Business logic web-env hidup di plugin DWebEnv**, bukan di inti:

```
routes/web.php → routes/desktop.php   ── inti cuma shell desktop + API plugin/AI/unsplash
routes plugin (plugins/*/routes.php, via {Nama}ServiceProvider)
   ↓
Controllers plugin (plugins/DWebEnv/Http/Controllers/) ── tipis: validate → delegate → respond
   ↓
Services plugin (plugins/DWebEnv/Services/)  ── business logic + shell call (Nginx/Supervisor/
                                                     Health/Php/Hosts/Mkcert/EnvGlobal/Project/Redis)
   ↓
Models (app/Models/ inti + plugins/DWebEnv/Models/) + SQLite  ── state
```

- **Inti (`app/`) 0-dependency ke plugin & widget** — `app/Services/` inti tinggal yang genuinely shared:
  `DatabaseService` (dipakai DTabula juga), `AiConfigService` (dipakai widget AiChat), `LockService`,
  `AiOneShotService`, `P2pService`/`P2pAgentService` (klien HTTP ke `p2pd`), dan trait
  `Concerns/MemoizedCache`.
  Konsep domain project di-abstraksi lewat interface `App\Contracts\ProjectDomainResolver`
  (default null di inti, diimplementasi DWebEnv); daftar plugin/widget terpasang lewat
  `App\Contracts\InstalledSurfaces` (dipakai gerbang lisensi tanpa `app/Licensing` menyentuh `App\Plugins\*`).
- **Yang tetap di inti cuma yang dibutuhkan SETIAP node** (ADR-016): `app/Licensing/`
  (gerbang lisensi & entitlement — [`60-licensing.md`](60-licensing.md)), `app/KeyVault/`
  (kustodi kunci penandatangan, dipakai pembeli & DWallet), `app/Commerce/` (substrat order
  yang dipakai kedua vertikal), `app/Mcp/` (Laravel sebagai MCP server —
  [`50-workspace/50-mcp-tools.md`](50-workspace/50-mcp-tools.md)).
  Domainnya sendiri tinggal di paketnya: apa yang dijual & byte rilisnya di `plugins/DMarket/`,
  barang fisik di `plugins/DMarketGoods/`, ledger logam di `plugins/DWallet/`, dan seluruh
  perkakas penandatangan di paket headless `DMarketIssuance`/`DWalletIssuance` yang **tak
  pernah ikut terkirim** ke mesin yang bukan penerbit.
  Saat inti perlu mengabari paket, ia **memancarkan event** (`CertRevoked`,
  `AuthorityEventStored`) atau membaca **registry** (`McpToolRegistry`, `PinnedBlobRegistry`) —
  tak pernah memanggil kelas paket langsung.
  Fitur desktop konkret (metrics, greeting, ai-chat) = **paket widget** (`widgets/*` backend opsional
  + `widgets/{Nama}/frontend/*`), inti 0-dependency balik — lihat [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md).
- **Controller wajib tipis**. Kalau ada `exec`, `shell_exec`, atau parsing file di controller, itu smell — pindahkan ke service.
- **Service** = unit testable, di-DI ke controller via constructor. Shell call mahal (mis. `brew services list`) di-cache via trait `app/Services/Concerns/MemoizedCache.php`.
- **Aksi tulis ke sistem sensitif** (Nginx reload, edit /etc/hosts) lewat `sudo -n` ke perintah yang sudah di-whitelist di `/etc/sudoers.d/server-manager`.

---

## Boundary: In-Repo vs Runtime

| Berada di repo | Berada di host runtime |
|---|---|
| Kode Laravel (`app/`, `routes/`, `resources/`) | Vhost Nginx untuk project lain (`/opt/homebrew/etc/nginx/servers/`) — `server.test` sendiri sudah tidak pakai nginx |
| Template launchd app (`deploy/launchd/com.dlabs.server-test*.plist`) | Working copy launchd app (`~/Library/LaunchAgents/com.dlabs.server-test*.plist`) |
| Source daemon (`{paket}/daemon/{slugDaemon}/`, atau `daemons/{slug}/` untuk core — Go, Python, Rust) | Artefak build+runtime daemon (`storage/daemons/{slugDaemon}/`: binary / `.venv` / socket / sqlite / identitas & store P2P, gitignored) |
| Storage conf native per-project (`storage/supervisor/conf.d/*.conf`) | Proses Supervisor native jalan (dikelola via `supervisorctl`) |
| Migration (`database/migrations/`) | Entry `/etc/hosts` per-project |
| Blok `"daemon"` di manifest paket pemilik (widget/plugin) **atau** `daemons/{slug}/manifest.json` (daemon core) | Unit `drunnerd` — ditemukan dari pemindaian manifest, tanpa artefak perantara + Sudoers (`/etc/sudoers.d/server-manager`) |
| Storage vhost project (`storage/nginx/{domain}.{conf,json}`) | DB MariaDB/PostgreSQL per-project |
| Deploy template (`deploy/nginx-metrics.conf`) | Redis instance + PHP-FPM master per versi |
| SQLite app (`database/database.sqlite`) | SQLite metricsd (`storage/daemons/metrics/metrics.sqlite`) |
| `widgets/AiChat/daemon/ai-chat/.env` (`CLAUDE_CODE_OAUTH_TOKEN` opsional — fallback macOS Keychain, gitignored) | Unix socket (`storage/daemons/ai-chat/aichatd.sock`, runtime, gitignored) |

Lihat [`30-runtime-paths.md`](30-runtime-paths.md) untuk inventaris lengkap.

---

## Catatan Asumsi

- **Single user, localhost, macOS** — tidak ada auth, tidak ada RBAC. Tabel `users` ada (default Laravel) tapi tidak dipakai untuk login.
- **Homebrew di Apple Silicon path** (`/opt/homebrew/`). Kalau di Intel Mac (`/usr/local/`) butuh adaptasi path.
- **Sudoers pre-configured** oleh `install.sh`. Tanpa itu, aksi tulis ke `/etc/hosts` & Nginx reload akan minta password.
