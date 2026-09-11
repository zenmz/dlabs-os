# Struktur Folder & Konvensi Naming

Layout repo + aturan main penamaan file/class/route. Sumber kebenaran: struktur folder aktual; konvensi adalah observasi dari kode existing.

> Tabel controller & command inti sengaja ditulis sebagai ringkasan per-keluarga, bukan enumerasi baris-per-kelas — enumerasi jadi sumber drift begitu ada kelas baru. Detail arsitektur plugin: [`50-workspace/README.md`](50-workspace/README.md).

---

## Tree top-level

```
server.test/
├── app/                       # Kode aplikasi Laravel
│   ├── Commerce/              # Primitif order lintas-vertikal (SigningKey, VerifyResult, Order/) — core
│   ├── Console/Commands/      # Artisan command custom (paket, daemon, lisensi, marketplace, p2p:listen)
│   ├── Contracts/             # Interface inti (ProjectDomainResolver, InstalledSurfaces) — batas ke plugin
│   ├── Events/, Listeners/, Jobs/  # Event core (mis. EntitlementChanged) + job antrean (rebuild aset, tarik artifact)
│   ├── Http/Controllers/      # Controller inti tipis: base + Workspace/ (shell desktop, preferensi, lock, p2p, lisensi)
│   ├── Licensing/             # Engine VERIFIKASI lisensi DLabsOS (App\Licensing\*, core, tanpa key) —
│   │                          # sisi PENERBIT (key vault, issuance) BUKAN di sini, lihat packages/ di
│   │                          # bawah + plugin admin/reseller. Detail: 60-licensing.md
│   ├── Marketplace/           # Barang fisik antar peer: Listing/Order/Reputation/Search/Store — core
│   ├── Mcp/                   # Laravel sebagai MCP server (Servers/ agregator + Tools/ core) — 50-workspace/50-mcp-tools.md
│   ├── Models/                # Model inti: Project, ProjectProcess, Setting, User
│   ├── Services/               # Service inti yang shared (Database/AiConfig/Lock/P2p + Concerns/) — server-mgmt pindah ke plugin
│   ├── Support/               # Impl default kontrak + DaemonManager, PluginManager/WidgetManager (scan+register
│   │                          # paket), PluginPackager (zip export/import), PluginLifecycle, McpToolRegistry,
│   │                          # *Layout, ThemePackager, dan Canonical (encoding kanonik + ed25519
│   │                          # DOMAIN-NETRAL, dipakai Licensing & Wallet)
│   ├── Wallet/                 # DWallet — ledger kepemilikan logam fisik. DomainSeparation/SignedStruct/Cert/Fee/Amount
│   │                          # + Merkle/ (RFC 6962, bukan hash agregat) + Ledger/ (LedgerFold state machine, inclusion
│   │                          # proof) + Ledger/Validation/ (NodeValidator #1-#13; #2/#13 eksplisit belum ditegakkan)
│   │                          # + Reserve/ (lot/allocation/mint authorization)
│   │                          # + KeyVault/ (bundle holder, 2 envelope: lokal machine-bound vs recovery package yang TIDAK)
│   │                          # + Holder/ (registrasi, recovery policy, second factor, notice, freeze) + Store/Models
│   │                          # + Store/StateRebuilder (state DITURUNKAN dari block, dipakai endpoint saldo plugin)
│   │                          # + Transport/ (WalletTopic — feed_id = sha256 nama, syarat kernel; WireCodec header+body;
│   │                          # DirectorySeal + MemberKeyEnvelope; FreshnessGate; SpendGate)
│   │                          # + Ledger/Fork/ (fork = BERHENTI final, bukan pilih cabang terpanjang)
│   │                          # + Store/Ingest/ (pipeline block & directory, karantina) + Store/Views/ (impl SQLite
│   │                          # empat read model) + Store/ReplicaBlockSource (store "yang saya dengar", fork = DATA;
│   │                          # beda tabel dari chain "yang saya terbitkan" yang fork-nya = bug) + WalletNode.
│   │                          # Sisi PENERBIT di packages/dwallet-issuer-kit/, wajah holder di plugins/DWallet/.
│   │                          # Status fase: 10-planning/70-dwallet/70-next-steps.md (bergerak per sesi).
│   │                          # Desain: 10-planning/70-dwallet/, arsitektur: 70-dwallet/62-arsitektur-implementasi.md
│   ├── Widgets/                # Backend opsional paket widget (di-scan WidgetManager)
│   └── Providers/             # Service provider standard (auto-register plugin providers + bind kontrak)
├── bin/
│   └── install.sh              # Setup idempotent macOS + Linux (binary metricsd lama sudah tidak di-commit)
├── bootstrap/                 # Bootstrap Laravel (skip)
├── config/                    # Config Laravel standard
├── database/
│   ├── migrations/            # Migration inti (projects/settings/users + license_*/dmarket_* core); migration
│   │                          # plugin/widget/package ada di foldernya sendiri — 4 lokasi, lihat 20-database.md
│   ├── factories/
│   ├── seeders/
│   └── database.sqlite        # DB internal (gitignored)
├── deploy/                    # Template ops (plist launchd, service.sh, conf newsyslog)
│   ├── nginx-metrics.conf      # Nginx location block (referensi historis, tidak dipakai server.test lagi)
│   ├── launchd/                # Lima template: app, queue, reverb, p2p-listen, runner.
│   │   ├── com.dlabs.server-test.plist        # Template LaunchAgent server.test (octane)
│   │   ├── com.dlabs.server-test-queue.plist  # Template LaunchAgent queue worker
│   │   └── com.dlabs.server-test.runner.plist # Template LaunchAgent drunnerd — menjalankan
│   │                                          # SEMUA daemon paket (00-reference/35-process-runner.md)
│   ├── newsyslog/              # Rotasi stdout runner (dipasang manual ke /etc/newsyslog.d/)
│   └── service.sh              # Wrapper launchctl (setara systemctl) — TIDAK menyentuh plist runner
├── docs/                      # Dokumen ini (reference/, planning/, research/, sessions/)
├── packages/                  # Package Composer LOKAL (path-repository di composer.json root) — BUKAN
│   │                          # "plugin" DLabsOS (tak ada manifest.json/window, tak kena plugin:uninstall)
│   ├── dmarket-licensing-kit/ # Engine PENERBIT lisensi role-agnostic (DLabs\DMarketLicensingKit\*):
│   │                          # KeyVault + Issuance + Order + CLI generik key:*/license:*, plus
│   │                          # migration dmarket_orders. Dipakai plugin admin & reseller dari sisi
│   │                          # berlawanan lewat service yang sama. Detail: 60-licensing.md
│   └── dwallet-issuer-kit/    # Sisi PENERBIT DWallet (DLabs\DWalletIssuerKit\*):
│                              # Issuance (binding + account_open atomic, rotasi key, freeze, second
│                              # factor), Store (jurnal idempotensi + chain lokal issuer), Transport/ (PoolPublisher
│                              # selalu subscribe-lalu-append; PoolSyncService "terbitkan yang belum terbit"),
│                              # MembershipIssuanceService (gerbang 2 introducer aktif), CLI dwallet:register /
│                              # member:add|join|status / epoch:rotate / publish / fork:simulate (digerbangi env).
│                              # Sisi VERIFIKASI-nya di app/Wallet/ (semua node)
├── plugins/{Nama}/            # SATU FOLDER per plugin dock (PascalCase; slug ada di manifest).
│   │                          # PHP datar di akar (PSR-4 App\Plugins\{Nama}), frontend/, daemon/{slug}/,
│   │                          # config/, Tests/, docs/, manifest.json, README.md.
│   │                          # Isi folder = isi .zip-nya = isi repo paketnya. Lihat 50-workspace/
│   └── ...                    # CONTOH, bukan daftar — daftar sebenarnya = scan plugins/*/manifest.json
├── widgets/{Nama}/            # SATU FOLDER per widget, struktur sama (PSR-4 App\Widgets\{Nama}).
│   └── ...                    # Lihat 50-workspace/20-widgets.md
├── daemons/                   # Source daemon CORE saja — yang tak punya paket pemilik.
│   │                          # Daemon milik paket tinggal di {paket}/daemon/{slugDaemon}/.
│   │                          # Runtime: go, python, rust. Artefak build → storage/daemons/{slug}/
│   ├── drunner/               # Runner proses Go (drunnerd) — milik CORE. Menjalankan & mengawasi
│   │                          # SEMUA daemon. Lihat 00-reference/35-process-runner.md
│   └── p2p/                   # Kernel P2P Rust (p2pd, iroh) — milik CORE, selalu hidup. Lihat
│                              # 00-reference/50-workspace/70-p2p/ untuk kontrak & modulnya
├── public/                    # DocumentRoot Nginx (skip build/)
├── resources/
│   ├── views/                 # Cuma views/workspace/index.blade.php (mount desktop Svelte) — view admin Blade sudah dihapus
│   ├── css/app.css            # Tailwind entry (desktop + plugin)
│   ├── js/kernel/              # Shell Svelte (BUKAN lagi js/desktop/): desktop/ (window manager, dock,
│   │                          # dialog) + components/ + lib/ + license/ + p2p/ (SDK ctx.p2p)
│   ├── themes/{slug}/          # Paket skin CSS murni (manifest kind:theme), di-inject runtime — 40-skins.md
│   └── assets/                # Gambar/SVG raw
├── routes/
│   ├── web.php                # Agregator tipis — require desktop.php
│   ├── desktop.php            # Route desktop & API inti (shell, plugin, preferensi, lock, p2p, lisensi)
│   ├── ai.php                 # Route AI (widget/asisten)
│   ├── channels.php           # Channel broadcast (Reverb)
│   └── console.php            # Closure command
│                              # (route admin.php sudah dihapus; route plugin di plugins/*/routes.php)
├── storage/
│   ├── nginx/                 # Vhost project (.conf + .json sidecar)
│   ├── supervisor/            # Template supervisor
│   │   └── conf.d/
│   ├── daemons/{slug}/        # Artefak build+runtime daemon (binary/.venv/socket/sqlite) — gitignored, per-mesin
│   └── app/, framework/, logs/ # Standard Laravel (mostly gitignored)
│                               # (logs/drunner/{slug}*.log = stdout/stderr unit, berotasi runner)
├── tests/
│   ├── Feature/               # Suite Pest (HTTP + integrasi), termasuk DocsBoundaryTest penegak aturan docs
│   ├── Unit/                  # Suite Pest unit
│   ├── Pest.php
│   └── TestCase.php
├── composer.json              # PHP deps
├── package.json               # Node deps
├── phpunit.xml
├── vite.config.js
└── README.md
```

Yang tidak ditampilkan / harus di-skip saat eksplorasi: `vendor/`, `node_modules/`, `.git/`, `storage/framework/`, `storage/logs/`, `bootstrap/cache/`, `public/build/`.

---

## Breakdown `app/`

### `app/Http/Controllers/` (inti — tipis)

Controller admin lama sudah dihapus. Yang tersisa di inti hanya pelayan desktop shell, di sub-namespace `Workspace\`:

| File | Cakupan |
|---|---|
| `Controller.php` | Base (extends Laravel) |
| `Workspace/DesktopController.php` | Render desktop `/` (mount Svelte + inline boot state) |
| `Workspace/PluginController.php` | `GET /api/plugins` — daftar plugin terpasang |
| `Workspace/UnsplashController.php` | Proxy Unsplash untuk background picker |
| `Workspace/{DesktopPreferences,DockOrder,SidebarWidth,WidgetLayout,WindowLayout,Theme}Controller.php` | Persist preferensi & layout desktop server-side (`settings`) |
| `Workspace/{Lock,Onboarding}Controller.php` | Lock screen PIN + wizard sambutan |
| `Workspace/P2pController.php` | Jembatan browser → `p2pd` (kontak/identitas) |
| `Workspace/LicensingController.php` | `GET/POST /api/licenses/*` — status, keputusan, masa coba |

Controller web-env (Projects/Nginx/Supervisor/Health/Dashboard/dst) hidup di plugin: `plugins/DWebEnv/Http/Controllers/` — lihat [`40-feature-map.md`](40-feature-map.md). Controller AI chat (`AiChatController`) **pindah ke widget** `widgets/AiChat/Http/Controllers/` (lihat [Widget](#appwidgets--paket-widget-backend) di bawah).

### `app/Models/` (inti)

| File | Tabel | Relasi |
|---|---|---|
| `Project.php` | `projects` | hasMany ProjectProcess. Relasi `workspace`/`domains`/`rootDomain` didaftarkan plugin DWebEnv via `resolveRelationUsing()` (inti tidak refer model plugin). Accessor `domain` lewat `ProjectDomainResolver`. |
| `ProjectProcess.php` | `project_processes` | belongsTo Project |
| `Setting.php` | `settings` | — |
| `User.php` | `users` | — (auth tidak dipakai) |

`Workspace` model **pindah ke plugin** (`plugins/DWebEnv/Models/Workspace.php`).

### `app/Services/` (inti — hanya yang shared)

Server-management (`Nginx/Supervisor/Health/Php/Hosts/Mkcert/EnvGlobal/BrewServicesProbe/Project/Redis`) **pindah ke** `plugins/DWebEnv/Services/`. Yang tersisa di inti:

| File | Fungsi |
|---|---|
| `DatabaseService.php` | Create/drop/reset DB MariaDB & PostgreSQL + `connectionFor()` — shared (DWebEnv **dan** DTabula) |
| `AiConfigService.php` | CRUD setting AI di `settings` — dipakai widget AiChat (`AiChatService`) |
| `AiOneShotService.php` | Panggilan AI sekali-jalan (tanpa sesi persisten) |
| `LockService.php` | Verifikasi/atur PIN lock screen — [`50-workspace/60-lock-onboarding.md`](50-workspace/60-lock-onboarding.md) |
| `P2pService.php` | Klien HTTP ke daemon `p2pd` (kontak, doc, feed, mailbox) — dipakai backend plugin P2P |
| `P2pAgentService.php` | Jalur agent di atas P2P |
| `Concerns/MemoizedCache.php` | Trait cache in-request untuk operasi shell mahal (dipakai inti + service plugin) |

`AiChatService` (+ controller/job/model chat) **pindah ke widget** `widgets/AiChat/`. `MetricsDaemonService` dan `AiService` sudah **dihapus** (keduanya yatim pasca-admin).

### `widgets/` — paket widget (backend)

Backend **opsional** milik paket widget (mirror `plugins/`, di-scan `WidgetManager`): satu folder `{Nama}/` dengan `{Nama}ServiceProvider.php` + `routes.php`, plus `Http/`, `Services/`, `Models/`, `Mcp/Tools/`, `database/migrations/` sesuai kebutuhan. Widget yang murni frontend cukup punya `manifest.json` + `frontend/` tanpa berkas PHP sama sekali.

Isinya **tidak dienumerasi** — katalog = filesystem `widgets/*/manifest.json`, detail tiap paket di README-nya (lihat [`00-naming-convention.md`](../00-naming-convention.md)). `WidgetManager.php` sendiri infra, bukan widget: ia men-scan `widgets/*/{Nama}ServiceProvider.php`.

Frontend paket widget di `widgets/{Nama}/frontend/` (satu folder dengan backendnya) — lihat [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md).

### `plugins/` — modul workspace + web-env

Satu folder per plugin (`manifest.json` + `{Nama}ServiceProvider.php` + `routes.php` + `Http/Controllers/` + opsional `Models/`, `Services/`, `database/migrations/`, plus `frontend/` dan `daemon/{slugDaemon}/`). Infra yang memindainya duduk di inti, bukan di sini: `app/Support/PluginManager.php` (scan+register) & `app/Support/PluginPackager.php` (export/import). Plugin **DWebEnv** kini paket web-env mandiri: punya controllers, models (termasuk `Workspace`), migrations, dan services server-management sendiri. **Detail lengkap**: [`50-workspace/README.md`](50-workspace/README.md) — jangan diduplikasi di sini.

### `app/Console/Commands/` — Artisan command custom

Istilah baku: **pack** (bungkus `.zip`), **install** (pasang), **uninstall** (copot). Logic bersama di `app/Support/PluginPackager.php`.

| File | Fungsi |
|---|---|
| `PluginPackCommand.php` | `php artisan plugin:pack {slug}` |
| `PluginInstallCommand.php` | `php artisan plugin:install {zip}` |
| `PluginUninstallCommand.php` | `php artisan plugin:uninstall {slug} [--force] [--purge]` |
| `WidgetPackCommand.php` | `php artisan widget:pack {slug}` (bungkus folder `widgets/{Nama}` apa adanya) |
| `WidgetInstallCommand.php` | `php artisan widget:install {zip}` (ekstrak satu folder lalu panggil `daemon:sync` otomatis) |
| `WidgetUninstallCommand.php` | `php artisan widget:uninstall {slug} [--force] [--purge]` (hapus folder paket lalu panggil `daemon:sync --purge`) |
| `ThemePackCommand.php` / `ThemeInstallCommand.php` / `ThemeUninstallCommand.php` | Siklus hidup skin (`theme:*`) — tanpa rebuild aset |
| `DaemonSyncCommand.php` | `php artisan daemon:sync {--slug=} {--purge} {--dry-run} {--abaikan-runner}` — build artefak daemon, lalu suruh `drunnerd` muat ulang; plist launchd hanya untuk slug yang TIDAK dipegang runner. Logic di `app/Support/DaemonManager.php`, klien runner di `app/Support/Runner.php`. |
| `P2pListen.php` | `p2p:listen` — proses permanen yang menyerap event SSE dari `p2pd` ke sisi Laravel (identitas, feed lisensi/katalog, mailbox order) |

Selain itu ada **keluarga command CLI untuk lisensi & marketplace** (`catalog:*`, `package:*`, `listing:*`, `market:order:*`, `market:receipt:*`, `merchant:*`, `license:catch-up`) — sengaja tidak dienumerasi di sini karena jumlahnya bergerak terus; `php artisan list` adalah katalog yang tak bisa basi, semantiknya di [`60-licensing.md`](60-licensing.md).

Perhatikan **tiga asal** command, jangan disamakan: `app/Console/Commands/` (inti), package `packages/dmarket-licensing-kit/` (`key:*`, `license:bundle:*`, `order:*` — sisi penerbit), dan **plugin** (`governance:*` ada di `plugins/DMarketGovernance/Console/Commands/`, bukan package).

---

## Breakdown `resources/views/`

```
views/
└── workspace/index.blade.php       # Satu-satunya view: mount shell desktop Svelte (<div id="desktop">)
```

Semua view Blade admin lama (dashboard/welcome/layouts/components/ai/health/hosts/nginx/projects/redis/supervisor) **sudah dihapus**. UI sekarang sepenuhnya Svelte (desktop shell + plugin), bukan server-rendered Blade.

---

## Konvensi Naming

### PHP class

| Layer | Pola | Contoh |
|---|---|---|
| Controller | `{Fitur}Controller` | `DWebEnvProjectController`, `DashboardController` (di plugin) |
| Service | `{Domain}Service` | `NginxService`, `DatabaseService` |
| Service trait | `Concerns/{Trait}` | `Concerns/MemoizedCache` |
| Model | `{Entity}` singular | `Project`, `Workspace`, `Setting` |
| Test | `{Subject}Test` | `ProjectManagerTest`, `SupervisorServiceTest` |

### Frontend UI

UI sekarang **Svelte**, bukan Blade. Shell desktop di `resources/js/kernel/` (`desktop/` window-manager + dock + dialog, `components/` pustaka UI bersama, `lib/`, `license/`, `p2p/`). Plugin per-app di `plugins/{Nama}/frontend/` (kontrak `mount(container, ctx)`/`unmount()`). Detail: [`50-workspace/README.md`](50-workspace/README.md). (Blade admin `<x-*>` + `layouts/app` sudah tidak ada.)

### Route

- Inti: `routes/web.php` cuma `require routes/desktop.php` (route desktop `/`, `/api/plugins`, `/api/unsplash`, `/api/ai-chat`). Semua dalam grup middleware `web`.
- Route plugin di-load per-plugin lewat `loadRoutesFrom()` di `{Nama}ServiceProvider` (prefix `api/plugins/{slug}`), **di luar** grup `web` → butuh `SubstituteBindings` eksplisit kalau pakai route-model-binding.
- Prefix + named group untuk area fitur; aksi non-standar = explicit `post/put/delete` + `->name('namespace.action')`; constraint pola `where`.

### Migration

`{timestamp}_{snake_action}_{table}_table.php`. Timestamp default Laravel; aksi singular (`create`, `add`, `encrypt`, dst). Tabel snake_case plural (`projects`, `project_processes`).

### Test (Pest)

- `tests/Feature/{Domain}Test.php` — end-to-end via HTTP (mis. `ProjectManagerTest.php`).
- `tests/Unit/{Service}Test.php` — service tanpa HTTP.
- Test milik **paket** tinggal di paketnya: `plugins/{Nama}/Tests/{Feature,Unit}/`, namespace
  `App\Plugins\{Nama}\Tests\…`. `phpunit.xml` memindai `plugins/*/Tests` dan `widgets/*/Tests`.
- Config Pest di `tests/Pest.php`, base class di `tests/TestCase.php`. Ikatan `TestCase` Pest
  **wajib menyebut direktori paket juga** — tanpa itu test gaya-fungsi di dalam paket lahir
  tanpa aplikasi Laravel, dan gagalnya berbunyi "Target class [config] does not exist".

### Runtime files

| Tempat | Pola |
|---|---|
| Vhost project | `storage/nginx/{domain}.conf` + `{domain}.json` (sidecar) |
| Supervisor template | `storage/supervisor/conf.d/{program}.conf` |
| Deploy template | `deploy/nginx-{area}.conf`, `deploy/launchd/*.plist` |
| Source daemon milik paket | `{paket}/daemon/{slugDaemon}/` (tracked, ikut `plugin:pack`/`widget:pack`) |
| Artefak daemon widget (binary Go / venv Python / socket / sqlite) | `storage/daemons/{slug}/` (gitignored, di-build `daemon:sync`) |
| Log stdout/stderr daemon | `storage/logs/drunner/{slug}*.log` (ditulis & dirotasi runner, gitignored) |

### Aset frontend

- `resources/css/app.css` — Tailwind entry tunggal.
- `resources/js/kernel/desktop/main.js` — entry Svelte desktop (mount ke `#desktop`). Tiap plugin punya entry `plugins/{Nama}/frontend/main.js` (code-split). (Alpine `resources/js/app.js` sudah dihapus bersama admin.)
- Build output di `public/build/` (Vite manifest + chunk).

---

## Folder yang harus AI agent skip

`vendor/`, `node_modules/`, `storage/daemons/` (artefak build daemon: `.venv`/binary/socket), `.git/`, `storage/framework/`, `storage/logs/`, `bootstrap/cache/`, `public/build/`, `database/database.sqlite`. Tidak ada info berguna untuk pemahaman kode di sana.
