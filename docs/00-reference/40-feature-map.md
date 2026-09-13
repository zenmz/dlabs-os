# Feature Map

Trace per-fitur: dari route URL sampai service & artefak runtime. Pakai ini untuk lompat ke kode tanpa crawling.

Dua subsistem core, **kernel P2P** dan **lisensi/commerce**, punya baris trace sendiri di bawah — keduanya bagian inti, bukan plugin. Frontend desktop ada di `resources/js/kernel/` (bukan `resources/js/desktop/`, folder itu tidak ada).

Fitur web-env (Projects/Nginx/Supervisor/Health/Hosts/Redis/Docker/ENV/PHP-FPM/Database) sepenuhnya ada di **plugin DWebEnv** (desktop Svelte, route `api/plugins/dwebenv/*`), bukan admin server terpisah — lihat section [Plugin DWebEnv](#plugin-dwebenv) + [`50-workspace/README.md`](50-workspace/README.md) untuk detail arsitektur, dan [`plugins/DWebEnv/README.md`](../../plugins/DWebEnv/README.md) untuk breakdown fitur lengkap (termasuk Import/Move project, hierarki workspace, `.dlabs/*.yml` sebagai source-of-truth Nginx/Supervisor/Database).

Konvensi tabel: **Route** = path + method, **Controller** & **Service** = file path dari repo root, **View** = `resources/views/...` (atau `—` kalau tidak ada / redirect), **Runtime** = file yang ditulis ke host.

---

## Web-env (Projects/Nginx/Supervisor/Health/Hosts/Redis/Docker/DB/PHP-FPM) → plugin DWebEnv

Semua fitur ini ada sepenuhnya di **plugin DWebEnv** (desktop, route `api/plugins/dwebenv/*`) — tidak ada admin server terpisah. Ini plugin, **bukan bagian inti** — feature-map inti tak memetakan isinya. **Breakdown lengkap** (peta fitur-lama→controller→service, runtime path, riwayat) ada di dokumen paketnya: [`plugins/DWebEnv/README.md`](../../plugins/DWebEnv/README.md) (ikut `plugin:pack`). Skema DB: [`20-database.md`](20-database.md).

**AI chat** juga **paket widget** `ai-chat` (bukan inti) — detail di README paketnya: [`widgets/AiChat/README.md`](../../widgets/AiChat/README.md). Yang tetap di **inti**: `AiConfigService` (shared, dipakai `AiChatService` widget) dan `AiOneShotService`; `AiService` lama sudah **dihapus**. Config AI admin lama (`ai.config`/`projects.ai.*`) **di-drop**, tidak dipindah.

---

## System metrics (metricsd)

**Paket widget** `metrics` + daemon Go `metricsd` (bukan inti) — daemon di-konsumsi **langsung dari browser** via SSE (satu koneksi, tak lewat Laravel). Feature-map inti tak memetakan isinya; detail (source/build/endpoint/SSE) ada di README paket: [`widgets/Metrics/README.md`](../../widgets/Metrics/README.md) + daemon [`widgets/Metrics/daemon/metrics/README.md`](../../widgets/Metrics/daemon/metrics/README.md). Kontrak daemon-milik-paket: [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md#daemon-widget-blok-manifest-daemon); runner yang menjalankannya: [`35-process-runner.md`](35-process-runner.md).

---

## AI chat daemon (aichatd)

**Paket widget** `ai-chat` + daemon Python `aichatd` (bukan inti) — beda dari `metricsd`, daemon ini diakses **hanya dari Laravel** (`AiChatService` via Unix socket), **bukan** langsung browser. Feature-map inti tak memetakan isinya; detail (source/socket/session/auth `CLAUDE_CODE_OAUTH_TOKEN`/endpoint) ada di README paket: [`widgets/AiChat/README.md`](../../widgets/AiChat/README.md) + daemon [`widgets/AiChat/daemon/ai-chat/README.md`](../../widgets/AiChat/daemon/ai-chat/README.md). Kontrak daemon-milik-paket: [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md#daemon-widget-blok-manifest-daemon).

---

## Kernel P2P (p2pd)

**Milik core**, bukan paket — daemon Rust `daemons/p2p/` (`manifest.json` `kind:"core"`), selalu hidup, tak bisa di-uninstall. Empat pipa generik (mailbox/topic/doc/feed) + direktori kontak, **buta domain**: kernel tak pernah tahu arti `app`/payload yang lewat.

| Item | Lokasi |
|---|---|
| Daemon | `daemons/p2p/src/` (binary `p2pd`, HTTP lokal `127.0.0.1:3040`) |
| SDK frontend | `resources/js/kernel/p2p/` → `ctx.p2p` (`mailbox`/`topic`/`doc`/`feed`) |
| Backend | `app/Services/P2pService.php` + `app/Console/Commands/P2pListen.php` (serap SSE → sisi Laravel) |
| Jembatan browser | `Workspace\P2pController` (kontak/identitas) |
| Kontrak lengkap | [`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md) — konsep, transport/API, direktori kontak, tiap pipa, trust model |

Semantik plugin (chat, order DMarket, wallet) **tidak** ada di kernel — itu aturan repo, bukan sekadar gaya.

---

## Lisensi & commerce (core)

| Item | Lokasi |
|---|---|
| Gerbang lisensi & entitlement | `app/Licensing/` + `app/KeyVault/` (semua node) — [`60-licensing/`](60-licensing/README.md) |
| Substrat order lintas-vertikal | `app/Commerce/` (semua node) |
| App Store: katalog, paket, order lisensi | `plugins/DMarket/` (protected, dikirim bersama core) |
| Barang fisik antar peer | `plugins/DMarketGoods/` (listing, pencarian menyebar, reputasi) |
| Sisi PENERBIT | `plugins/DMarketIssuance/` (paket **headless** — hanya mesin penerbit) |
| API | `GET /api/licenses/*`, `POST /api/licenses/decision/{product_id}/require` (`Workspace\LicensingController`) |
| Gerbang frontend | `resources/js/kernel/license/` (`client.js` → `ctx.license`, `restrictedShell.js`) + komponen `resources/js/kernel/desktop/LicenseGate.svelte` (dipasang `Window.svelte::gateOrNull`) |
| Tabel | `license_*`, `dmarket_*` — [`20-database.md`](20-database.md#tabel-inti-lisensi--commerce) |

Plugin operasional (`DMarketCatalog`, `DMarketOrderApproval`, `DMarketReseller`, `DMarketReleasePublishing`, dst.) = **wajah UI** dan tak dikirim bersama core; mencopotnya tak menghapus data lisensi/order.

---

## Workspace & Plugin

> Root `/` — landing page utama project ini.

| Item | Lokasi |
|---|---|
| Route desktop | `GET /` → `Workspace\DesktopController@index` (nama route `workspace`) |
| Redirect lama | `GET /workspace` → redirect 301 ke `/` (backward-compat bookmark/localStorage lama) |
| View desktop | `resources/views/workspace/index.blade.php` (`<body class="desktop-body">`, dipakai untuk scope background parallax) |
| Frontend desktop | `resources/js/kernel/` (**bukan** `js/desktop/`, folder itu sudah tidak ada): `desktop/` (`Desktop`/`Window`/`windowStore`/`pluginLoader`/`Background`/dialog/theme + registry widget `widgetLoader`/`WidgetHost`/`widgetContext`) + `components/` (pustaka UI bersama) + `lib/` + `license/` (`ctx.license`) + `p2p/` (`ctx.p2p`). Fitur konkret bukan di kernel — jadi paket widget/plugin di `widgets/{Nama}/frontend/*` & `plugins/{Nama}/frontend/*` (kernel tak hard-import) |
| Dock | Vertikal di sisi kiri, tiap ikon kotak rounded (squircle ala macOS) glass individual. |
| Background | `kernel/Background.svelte` — layer blob gradient blur beranimasi (drift + parallax mouse), di-scope ke workspace via class `desktop-body` di `app.css` |
| Route daftar plugin | `GET /api/plugins` → `Workspace\PluginController@index` |
| Service | `plugins/PluginManager.php` |
| Plugin terpasang | Scan `plugins/*/manifest.json` (sumber kebenaran, dikonsumsi `GET /api/plugins`) + frontend `plugins/{Nama}/frontend/`. Detail tiap paket di README-nya (`plugins/{Nama}/README.md`). Docs tak mengenumerasi — lihat [`50-workspace/10-plugins.md`](50-workspace/10-plugins.md) |
| Widget terpasang | Scan `widgets/{Nama}/frontend/*/manifest.json` + backend opsional `widgets/{Nama}`. Detail tiap paket di README-nya. System Monitor = surface `kind:'window'` milik paket widget. Lihat [`50-workspace/20-widgets.md`](50-workspace/20-widgets.md) |
| Pack/install/uninstall | plugin: `plugin:pack`/`plugin:install`/`plugin:uninstall`; widget: `widget:pack`/`widget:install`/`widget:uninstall` — logic sama di `plugins/PluginPackager.php` (backend opsional utk widget; uninstall default hapus-file-saja, `--purge` utk drop tabel) |
| Detail arsitektur lengkap | [`50-workspace/README.md`](50-workspace/README.md) |

### Plugin DWebEnv

> **DWebEnv = UI web-env satu-satunya**: seluruh manajemen web-env (Projects/Nginx/Supervisor/Health/Hosts/Redis/Docker/ENV/DB/PHP-FPM) ada di plugin ini, tidak ada admin server terpisah. Paket **mandiri "1 paket"** (controllers, models termasuk `Workspace`, migrations, services server-management sendiri). Inti (`app/`) 0-dependency ke plugin (interface `App\Contracts\ProjectDomainResolver`, acid-tested).

Tabel trace "Web-env" di atas cukup untuk lompat route→service inti. **Breakdown lengkap paket**
(controllers, models, migrations, services, fitur Import/Move project, Nginx, SSL mkcert,
PhpService, Supervisor daemon-truth, edge-graph) ada di **README paket** — detail satu plugin tinggal
di paketnya, bukan di feature-map inti. Dokumen paket ini ikut `plugin:pack`:
[`plugins/DWebEnv/README.md`](../../plugins/DWebEnv/README.md). Skema DB: [`20-database.md`](20-database.md).

